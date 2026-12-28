//! From an archive or folder to a mod in the library.
//!
//! Paths that lead out of the folder, whole paths, links, alternate data streams, names that Windows keeps for devices and archives that
//! grow without limit are all refused before anything reaches the library. What kind of archive it is, its first bytes say, not its name.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::adapters::Adapter;
use nyxara_manager::config::{Paths, Settings};
use nyxara_manager::disk::{self, About};
use nyxara_manager::downloads::is_repo;
use nyxara_manager::library::{guess_category, BESIDE_DLLS, CATEGORIES};
use nyxara_manager::manifest::{Manifest, Rule};
use nyxara_manager::places::{is_vise, part_of_vise};
use nyxara_manager::records::{Mod, ModFile};
use nyxara_manager::state::State;
use nyxara_manager::trust::{self, assess_file, HashRegistry, Verdict};
use nyxara_manager::util::{self, hash_file, safe_rel};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

pub const DEPLOYABLE: [&str; 4] = ["script", "archive", "config", "data"];
const JUNK: [&str; 3] = [".ds_store", "thumbs.db", "desktop.ini"];
/// Never part of the game.
const SETUP_FILES: [&str; 10] = [".bat", ".cmd", ".ps1", ".sh", ".exe", ".msi", ".pdb", ".lib", ".h", ".exp"];
const DOC_FILES: [&str; 10] = [".txt", ".md", ".rst", ".url", ".pdf", ".html", ".png", ".jpg", ".jpeg", ".webp"];
const DEVELOPER_DIRS: [&str; 16] = ["doc", "docs", "src", "source", "sdk", "include", "lib", "libs", "installer", "example", "examples", "licenses", "licences", "screenshots", "tools", "tests"];
const FOR_ONE_RUNNER: [&str; 8] = ["asi", "plugin", "victory", "victory-darner", "foxhound", "darner", "larp", "vodka"];
const GAME_DIRS: [&str; 11] = ["data", "scripts", "mods", "plugins", "dlc", "update", "x64", "common", "platform", "stream", "vise"];
const FAST_HASH: u64 = 16 << 20;

fn is_doc(rel: &str) -> bool {
    pattern!(r"(?i)^(readme|license|licence|changelog|credits|install(ation)?|notes)[^/]*$").is_match(rel)
}

fn is_preview(rel: &str) -> bool {
    pattern!(r"(?i)^(preview|thumbnail|thumb|screenshot|cover)\.(png|jpe?g|webp)$").is_match(rel)
}

/// The mod changes files inside the game's own archives, which is a job for the RPF Manager.
#[derive(Debug)]
pub struct ArchivePackage;

impl fmt::Display for ArchivePackage {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "This mod changes files inside the game's archives. Install it in the RPF Manager.")
    }
}

impl std::error::Error for ArchivePackage {}

/// The archive holds versions or extras in folders of their own, and only the user knows which ones to use.
#[derive(Debug, Clone)]
pub struct NeedsChoice {
    pub options: Vec<String>,
    /// Only one can be used.
    pub single: bool,
}

impl fmt::Display for NeedsChoice {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "Choose what to install from this archive.")
    }
}

impl std::error::Error for NeedsChoice {}

type Known = HashSet<String>;

fn top(rel: &str) -> &str {
    rel.split('/').next().unwrap_or(rel)
}

fn is_junk(name: &str) -> bool {
    JUNK.contains(&name.to_lowercase().as_str())
}

/// Folders to choose from, if there is something to choose.
pub fn folder_options(files: &[String], known: &Known) -> Option<NeedsChoice> {
    let mut folders: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for rel in files {
        let ending = disk::ending(rel);
        let useful = !SETUP_FILES.contains(&ending.as_str()) && !DOC_FILES.contains(&ending.as_str()) && !is_junk(&disk::name(rel));
        match rel.split_once('/') {
            None if useful && !is_doc(rel) && !is_preview(rel) => return None,       // the mod itself is at the top; its folders belong to it
            Some((name, rest)) if useful && name != "__MACOSX" && !known.contains(&name.to_lowercase()) && !DEVELOPER_DIRS.contains(&name.to_lowercase().as_str()) => {
                folders.entry(name.into()).or_default().insert(rest.to_lowercase());
            }
            _ => {}
        }
    }
    if folders.len() < 2 {
        return None;
    }
    let same: Vec<&String> = folders.iter().filter(|(name, files)| folders.iter().any(|(other, others)| other != *name && !files.is_disjoint(others))).map(|(name, _)| name).collect();
    let by_name = |all: Vec<&String>, single| {
        let mut options: Vec<String> = all.into_iter().cloned().collect();
        options.sort_by_key(|name| name.to_lowercase());
        Some(NeedsChoice { options, single })
    };
    if !same.is_empty() {                                // one folder for each runner is sorted out without asking
        return if same.iter().any(|name| FOR_ONE_RUNNER.contains(&name.to_lowercase().as_str())) { None } else { by_name(same, true) };
    }
    let option = |name: &str| pattern!(r"(?i)^\d+[ ._-]|option|variant|choose").is_match(name)
        || pattern!(r"(?i)(?:^|[^a-z])(?:\d+k|lite|minimal|full|no[ _-]?[a-z]+|low|medium|high|ultra|default|standard)(?:[^a-z]|$)").is_match(name);
    if folders.keys().all(|name| option(name)) { by_name(folders.keys().collect(), false) } else { None }
}

/// Keep the chosen folders, with what is in them moved to the top.
fn use_folders(root: &Path, options: &[String], choice: &[String]) -> Result<()> {
    for name in options {
        let folder = root.join(name);
        for path in if choice.contains(name) { disk::walk(&folder) } else { Vec::new() } {
            let target = root.join(disk::below(&path, &folder));
            disk::make_parent(&target)?;
            disk::rename(&path, &target)?;
        }
        let _ = disk::remove_tree(&folder);
    }
    Ok(())
}

pub fn classify(rel: &str) -> &'static str {
    match disk::ending(rel).as_str() {
        ".dll" | ".asi" | ".lua" | ".cs" | ".js" | ".py" | ".luau" => "script",
        ".rpf" | ".pak" | ".ucas" | ".utoc" => "archive",
        ".meta" | ".ini" | ".cfg" | ".json" | ".xml" | ".yml" | ".yaml" | ".toml" => "config",
        _ => "data",
    }
}

// ------------------------------------------------------------ unpacking
/// `nyxara-mod.json`, or what an archive mod from before had: another `*-mod.json` with the mod's name and its list of files.
fn archive_manifest(path: &Path) -> bool {
    let name = disk::name(path);
    name == "nyxara-mod.json" || name.ends_with("-mod.json") && disk::size(path).is_ok_and(|size| size <= 16 << 20)
        && util::read_json::<Value>(path).is_some_and(|data| data.get("files").is_some_and(Value::is_array) && data.get("name").is_some())
}

fn check<'a>(entries: impl Iterator<Item = (&'a str, u64)>, limit: u64) -> Result<()> {
    let mut total = 0u64;
    for (name, size) in entries {
        safe_rel(name).map_err(|error| anyhow!("Unsafe archive entry rejected: {error}"))?;
        total = total.saturating_add(size);
    }
    if total > limit {
        bail!("Archive expands beyond the configured size limit (zip bomb?)");
    }
    Ok(())
}

/// Everything in a folder as a zip.
pub fn pack(folder: &Path, target: &Path) -> Result<()> {
    let options = zip::write::SimpleFileOptions::default().large_file(true);
    let mut out = zip::ZipWriter::new(File::create(target).about(target)?);
    for file in disk::walk(folder) {
        out.start_file(disk::below(&file, folder), options)?;
        io::copy(&mut File::open(&file).about(&file)?, &mut out)?;
    }
    out.finish()?;
    Ok(())
}

fn damaged(file: &Path) -> nyxara_core::error::Error {
    anyhow!("{} is damaged, or not an archive.", disk::name(file))
}

fn unpack_zip(from: &Path, to: &Path, limit: u64) -> Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(from).about(from)?).map_err(|_| damaged(from))?;
    let mut entries = Vec::new();
    for at in 0..archive.len() {
        let one = archive.by_index_raw(at)?;
        if one.name().ends_with(['/', '\\']) {
            continue;                                    // some tools write folders with a backslash
        }
        if one.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            bail!("Archive contains a symlink ({}); rejected", one.name());
        }
        entries.push((at, one.name().to_string(), one.size()));
    }
    check(entries.iter().map(|(_, name, size)| (name.as_str(), *size)), limit)?;
    for (at, name, size) in entries {
        let target = to.join(safe_rel(&name)?);
        disk::make_parent(&target)?;
        let mut file = File::create(&target).about(&target)?;
        // an entry that is larger than it says is cut off, and then its fingerprint does not fit
        io::copy(&mut io::Read::take(archive.by_index(at)?, size + 1), &mut file).map_err(|error| anyhow!("{name} could not be unpacked: {error}"))?;
    }
    Ok(())
}

fn unpack_7z(from: &Path, to: &Path, limit: u64) -> Result<()> {
    let mut archive = sevenz_rust2::ArchiveReader::open(from, sevenz_rust2::Password::empty()).map_err(|_| damaged(from))?;
    check(archive.archive().files.iter().filter(|one| !one.is_directory()).map(|one| (one.name(), one.size())), limit)?;
    archive.for_each_entries(|entry, data| {
        if !entry.is_directory() {
            let target = to.join(safe_rel(entry.name()).map_err(io::Error::other)?);
            std::fs::create_dir_all(target.parent().unwrap_or(to))?;
            io::copy(data, &mut File::create(&target)?)?;
        }
        Ok(true)
    })?;
    Ok(())
}

fn unpack_rar(from: &Path, to: &Path, limit: u64) -> Result<()> {
    let entries = unrar::Archive::new(from).open_for_listing()?.collect::<Result<Vec<_>, _>>()?;
    let names: Vec<(String, u64)> = entries.iter().filter(|one| one.is_file()).map(|one| (one.filename.to_string_lossy().into_owned(), one.unpacked_size)).collect();
    check(names.iter().map(|(name, size)| (name.as_str(), *size)), limit)?;
    let mut archive = unrar::Archive::new(from).open_for_processing()?;
    while let Some(at) = archive.read_header()? {
        archive = if at.entry().is_file() {
            let target = to.join(safe_rel(&at.entry().filename.to_string_lossy())?);
            disk::make_parent(&target)?;
            at.extract_to(&target)?
        } else {
            at.skip()?
        };
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path, limit: u64) -> Result<()> {
    let mut total = 0;
    for path in disk::walk(from) {
        if disk::is_link(&path) {
            bail!("Folder contains a symlink ({}); rejected", disk::name(&path));
        }
        total += disk::size(&path)?;
        if total > limit {
            bail!("Folder exceeds the configured size limit");
        }
        disk::copy(&path, to.join(safe_rel(&disk::below(&path, from))?))?;
    }
    Ok(())
}

/// Unpack an archive, or copy a folder.
pub fn extract(from: &Path, to: &Path, limit: u64) -> Result<()> {
    if from.is_dir() {
        return copy_folder(from, to, limit);
    }
    let head = disk::head(from, 8)?;
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        unpack_zip(from, to, limit)?;
    } else if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        unpack_7z(from, to, limit)?;
    } else if head.starts_with(b"Rar!") {
        unpack_rar(from, to, limit)?;
    } else {
        bail!("{}: unsupported format (use .zip, .7z, .rar or a folder)", disk::name(from));
    }
    match disk::walk(to).into_iter().find(|path| disk::is_link(path)) {
        Some(link) => bail!("Archive contains a symlink ({}); rejected", disk::name(link)),
        None => Ok(()),
    }
}

/// Names of real folders of the game, which are never only a wrapper around the mod.
fn known_dirs(settings: &Settings) -> Known {
    let mut known: Known = GAME_DIRS.iter().map(|name| name.to_string()).collect();
    known.extend(Some(top(settings.loader_dir.trim_matches('/')).to_lowercase()).filter(|name| !name.is_empty()));
    known.extend(settings.game().and_then(|game| disk::list(game).ok()).into_iter().flatten().filter(|path| path.is_dir()).map(|path| disk::name(path).to_lowercase()));
    known
}

/// Go into wrappers of one folder ("ModName/ModName/…"), but never into a real folder of the game such as `data`, and never past the
/// folder that holds mod.json.
fn flatten(mut root: PathBuf, known: &Known) -> PathBuf {
    loop {
        let inside = disk::list(&root).unwrap_or_default();
        if inside.iter().any(|path| disk::name(path).eq_ignore_ascii_case("mod.json")) {
            return root;
        }
        let real: Vec<&PathBuf> = inside.iter().filter(|path| !is_junk(&disk::name(path)) && disk::name(path) != "__MACOSX")
            .filter(|path| path.is_dir() || !DOC_FILES.contains(&disk::ending(path).as_str())).collect();     // a readme beside the folder
        match real[..] {
            [one] if one.is_dir() && !known.contains(&disk::name(one).to_lowercase()) => root = one.clone(),
            _ => return root,
        }
    }
}

// ------------------------------------------------------------ what goes where
fn by_rules(rel: &str, rules: &[Rule]) -> Option<String> {
    let into = |to: &str, rest: &str| if to.is_empty() { rest.to_string() } else { format!("{to}/{rest}") };
    rules.iter().find_map(|rule| {
        if rule.from.is_empty() {
            return Some(into(&rule.to, rel));
        }
        let rest = rel.strip_prefix(&rule.from)?;
        if rest.is_empty() {
            return Some(if rule.to.is_empty() { disk::name(rel) } else { rule.to.clone() });
        }
        rest.strip_prefix('/').map(|rest| into(&rule.to, rest))
    })
}

fn inside(folder: &str, rel: &str) -> String {
    if folder.is_empty() || rel.to_lowercase().starts_with(&format!("{}/", folder.to_lowercase())) { rel.into() } else { format!("{folder}/{rel}") }
}

/// Folder inside an archive that holds the plugins, such as bin/ beside an installer. Plugins are only loaded from the mods folder
/// itself, so what is in there has to move up.
fn plugin_folder(files: &[String], known: &Known) -> String {
    for ending in [".asi", ".dll"] {
        if let Some(first) = files.iter().filter(|rel| disk::ending(rel) == ending).min_by_key(|rel| rel.matches('/').count()) {
            let folder = first.rsplit_once('/').map_or("", |(folder, _)| folder);
            return if known.contains(&top(folder).to_lowercase()) { String::new() } else { folder.into() };
        }
    }
    String::new()
}

#[derive(Debug, Default, PartialEq)]
pub struct InstallMap {
    /// Place in the mod, and where that file is in the archive.
    pub deploy: IndexMap<String, String>,
    pub docs: Vec<String>,
    pub thumbnail: Option<String>,
}

pub fn build_install_map(files: &[String], about: &Manifest, loader_dir: &str, adapter: Option<&Adapter>, known: &Known) -> Result<InstallMap> {
    let (mut map, given) = (InstallMap::default(), about.from_file);
    if !given && is_vise(files.iter().map(String::as_str)) {     // VISE itself: what it runs with goes beside the launcher, as it is packed
        let (deploy, docs): (Vec<&String>, Vec<&String>) = files.iter().partition(|rel| part_of_vise(rel));
        return Ok(InstallMap { deploy: deploy.into_iter().map(|rel| (rel.clone(), rel.clone())).collect(), docs: docs.into_iter().cloned().collect(), thumbnail: None });
    }
    let mut base = if given { String::new() } else { plugin_folder(files, known) };
    let low = |rel: &str| rel.to_lowercase();
    // Other folders, such as bin/ with libraries, stay with the plugin. Not so variants of it, and parts for developers.
    let mut left_out: Known = DEVELOPER_DIRS.iter().map(|name| name.to_string()).collect();
    left_out.extend(files.iter().filter(|rel| !base.is_empty() && low(rel).ends_with(".asi") && !rel.starts_with(&format!("{base}/"))).map(|rel| low(top(rel))));
    let names: HashSet<String> = files.iter().map(|rel| low(rel)).collect();
    let plugin = names.iter().any(|name| name.ends_with(".asi"));
    let beside = names.iter().any(|name| BESIDE_DLLS.contains(&name.as_str()));
    if !given && !plugin && beside {
        if names.iter().any(|name| !name.contains('/') && matches!(disk::ending(name).as_str(), ".bat" | ".cmd" | ".ps1")) {
            left_out.extend(["config".to_string(), "scripts".to_string()]);      // what the mod's own installer works with
        }
        base.clear();
    }
    if !given && base.is_empty() && plugin && names.iter().any(|name| name.starts_with("mods/") && name.ends_with(".asi")) {
        // Packed as "mods" with extras for one runner or for the installer. Only the mods folder is the mod.
        left_out.extend(names.iter().filter(|name| name.contains('/')).map(|name| top(name).to_string()).filter(|name| name != "mods" && (name == "bin" || !known.contains(name))));
    }
    let lua = !given && names.contains("main.lua");
    let mut taken = HashSet::new();
    for rel in files {
        let (name, at_top, ending) = (low(&disk::name(rel)), !rel.contains('/'), disk::ending(rel));
        if is_junk(&name) || rel.starts_with("__MACOSX/") {
            continue;
        }
        if at_top && is_preview(rel) {
            map.thumbnail.get_or_insert_with(|| rel.clone());
            map.docs.push(rel.clone());
            continue;
        }
        let mut place = rel.clone();
        let as_doc = if at_top && (is_doc(rel) || matches!(ending.as_str(), ".md" | ".rst" | ".url")) {
            true
        } else if !about.install.is_empty() {
            by_rules(rel, &about.install).map(|to| place = to).is_none()        // no rule of the mod wants it
        } else if !given && SETUP_FILES.contains(&ending.as_str()) {
            true                                         // installers and parts for developers stay out of the game
        } else if plugin && name == "xinput1_4.dll" {
            true                                         // starts ViceHook in runners without a mods folder; harmful in the others
        } else if base.is_empty() && !at_top && (!plugin && beside || plugin && !left_out.contains("mods")) && left_out.contains(&low(top(rel))) {
            true
        } else if let Some(rest) = rel.strip_prefix(&format!("{base}/")).filter(|_| !base.is_empty()) {
            place = rest.into();
            false
        } else {
            !base.is_empty() && left_out.contains(&low(top(rel)))
        };
        if as_doc {
            map.docs.push(rel.clone());
            continue;
        }
        if about.install.is_empty() {
            let kind = classify(rel);
            place = match adapter {
                Some(one) if lua && !one.script_dir.is_empty() => format!("{}/{}/{rel}", one.script_dir, about.id),       // a Lua mod keeps to a folder of its own
                _ if kind == "script" && at_top && !loader_dir.is_empty() => format!("{}/{rel}", loader_dir.trim_matches('/')),
                Some(one) => match ending.as_str() {
                    ".asi" | ".dll" => inside(&one.plugin_dir, &place),
                    ".lua" | ".cs" | ".js" | ".py" => inside(&one.script_dir, &place),
                    _ if kind == "archive" => inside(&one.archive_dir, &place),
                    _ => place,
                },
                None => place,
            };
        }
        let place = safe_rel(&if about.target_dir.is_empty() { place } else { format!("{}/{place}", about.target_dir) })?;
        if !taken.insert(low(&place)) {
            bail!("Mod maps two files onto the same path: {place}");
        }
        map.deploy.insert(place, rel.clone());
    }
    Ok(map)
}

// ------------------------------------------------------------ installing
/// What is known about a mod before it is installed, and what the user wants of it.
pub struct Request<'a> {
    pub source: &'a Path,
    /// What the mod's page said. It fills in whatever mod.json does not.
    pub origin: Map<String, Value>,
    pub cover: Option<PathBuf>,
    /// A new version takes the place of this mod, even if its mod.json was renamed.
    pub keep_id: &'a str,
    pub choice: Option<Vec<String>>,
    /// Files the user wants to leave out.
    pub skip: Vec<String>,
    /// Hears each step: read, check, copy, order.
    pub tell: &'a dyn Fn(&str),
}

impl<'a> Request<'a> {
    pub fn new(source: &'a Path) -> Self {
        Self { source, origin: Map::new(), cover: None, keep_id: "", choice: None, skip: Vec::new(), tell: &|_| {} }
    }
}

/// A mod that is unpacked, and understood.
pub struct Opened {
    _box: disk::Box,
    root: PathBuf,
    pub about: Manifest,
    pub map: InstallMap,
    pub choice: Vec<String>,
}

/// Unpack a mod and find out what installing it would do. Nothing is changed yet.
pub fn open(ask: &Request, paths: &Paths, settings: &Settings, installed: &IndexMap<String, Mod>, adapter: Option<&Adapter>) -> Result<Opened> {
    let source = ask.source;
    if !source.exists() {
        bail!("{} does not exist", source.display());
    }
    let given = |key: &str| ask.origin.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let unpacked = disk::Box::new(&paths.tmp(), "ingest_")?;
    (ask.tell)("read");
    extract(source, &unpacked, settings.extract_limit())?;
    (ask.tell)("check");
    if disk::walk(&*unpacked).iter().any(|path| archive_manifest(path)) || disk::folders(&*unpacked).iter().any(|path| matches!(disk::ending(path).as_str(), ".rpf" | ".ttpf")) {
        return Err(ArchivePackage.into());
    }
    let known = known_dirs(settings);
    let mut root = flatten(unpacked.to_path_buf(), &known);
    let manifest = disk::list(&root)?.into_iter().find(|path| path.is_file() && disk::name(path).eq_ignore_ascii_case("mod.json"));
    let other_name = if source.is_file() { disk::stem(source) } else { disk::name(source) };
    let mut about = match &manifest {
        Some(file) => {
            let data = disk::read(file)?;
            serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data)).map_err(nyxara_core::error::Error::from).and_then(|data| Manifest::read(&data, &other_name)).map_err(|error| anyhow!("mod.json invalid: {error}"))?
        }
        None => Manifest::named(&Some(given("title")).filter(|title| !title.is_empty()).unwrap_or(other_name)),       // the mod's page knows its name
    };
    if !ask.keep_id.is_empty() {
        about.id = ask.keep_id.into();
    }
    if (!about.from_file || about.version == "0") && !given("version").is_empty() {
        about.version = given("version");
    }
    for (field, key) in [(&mut about.author, "author"), (&mut about.description, "summary")] {
        if field.is_empty() { *field = given(key); }
    }
    let files = |root: &Path| -> Vec<String> { disk::walk(root).iter().filter(|path| Some(*path) != manifest.as_ref()).map(|path| disk::below(path, root)).collect() };
    let mut choice = ask.choice.clone().unwrap_or_default();
    if let Some(options) = (!about.from_file).then(|| folder_options(&files(&root), &known)).flatten() {
        if ask.choice.is_none() {                        // the same as the last time, if that is still there
            choice = installed.get(&about.id).map(|one| one.choice.clone()).filter(|before| before.iter().all(|name| options.options.contains(name))).unwrap_or_default();
        }
        if !choice.iter().any(|name| options.options.contains(name)) {
            return Err(options.into());
        }
        use_folders(&root, &options.options, &choice)?;
        root = flatten(root, &known);
    }
    let mut rels = files(&root).iter().map(|rel| safe_rel(rel)).collect::<Result<Vec<_>>>()?;
    rels.sort();
    let map = build_install_map(&rels, &about, &settings.loader_dir, adapter, &known)?;
    if map.deploy.is_empty() {
        bail!("Nothing installable found in this archive.");
    }
    Ok(Opened { _box: unpacked, root, about, map, choice })
}

impl Opened {
    pub fn size(&self, rel: &str) -> u64 {
        disk::size(self.root.join(rel)).unwrap_or(0)
    }
}

/// Put a mod into the library. Returns what was noted about it, and whether it took the place of an earlier version.
pub fn ingest(ask: Request, paths: &Paths, settings: &Settings, installed: &IndexMap<String, Mod>, adapter: Option<&Adapter>, state: &State) -> Result<(Mod, bool)> {
    let Opened { _box, root, about, map: InstallMap { mut deploy, docs, thumbnail: mut thumb }, choice } = open(&ask, paths, settings, installed, adapter)?;
    let left: HashSet<String> = ask.skip.iter().map(|rel| rel.to_lowercase()).collect();
    deploy.retain(|place, _| !left.contains(&place.to_lowercase()));
    if deploy.is_empty() {
        bail!("Every file of this mod was left out, so there is nothing to install.");
    }
    (ask.tell)("copy");
    let stage = disk::Box::new(&paths.tmp(), "stage_")?;
    let (mut files, registry) = (IndexMap::new(), HashRegistry::open(&paths.known_hashes())?);
    for (place, rel) in &deploy {
        let out = stage.join("files").join(place);
        disk::copy(root.join(rel), &out)?;
        let size = disk::size(&out)?;
        let fast = size >= FAST_HASH && !trust::runs(&disk::ending(place));
        let algorithm = if fast { "blake3" } else { "sha256" };
        let sha = hash_file(&out, algorithm)?;
        let Verdict { badge, details } = if fast { Verdict::new("Data", "BLAKE3 fingerprint for large asset") } else { assess_file(&out, Some(&sha), &registry)? };
        files.insert(place.clone(), ModFile { kind: classify(place).into(), sha, hash_algorithm: algorithm.into(), size, risk: badge, risk_details: details, ..Default::default() });
    }
    for rel in &docs {
        disk::copy(root.join(rel), stage.join("docs").join(rel))?;
    }
    if let Some(cover) = ask.cover.filter(|cover| thumb.is_none() && cover.is_file()) {
        let name = format!("cover{}", picture_ending(&disk::head(&cover, 4)?));
        disk::copy(cover, stage.join("docs").join(&name))?;
        thumb = Some(name);
    }
    let has_scripts = files.values().any(|file: &ModFile| file.kind == "script");
    let category = if CATEGORIES.contains(&about.category.as_str()) { about.category.clone() } else { guess_category(&about.name, files.keys().map(String::as_str), has_scripts).into() };
    let mut record = Mod {
        id: about.id.clone(), name: about.name, version: about.version, author: about.author, description: about.description, loader: about.loader, requires: about.requires,
        conflicts: about.conflicts, game_builds: about.game_builds, files, docs, thumbnail: thumb, has_scripts, category,
        github: if is_repo(&about.github) { about.github } else { String::new() }, choice, inferred: !about.from_file, source: ask.source.to_string_lossy().into(),
        added: util::now("%Y-%m-%d %H:%M:%S"), origin: ask.origin, ..Default::default()
    };
    (ask.tell)("order");
    let last = paths.staging().join(&record.id);
    let replaced = installed.contains_key(&record.id) || last.exists();
    if let Some(before) = installed.get(&record.id) {
        record.compatible_builds = before.compatible_builds.clone();
        record.previous = Some(Box::new(Mod { previous: None, ..before.clone() }));
        if record.origin.is_empty() { record.origin = before.origin.clone(); }
        if before.category_chosen { (record.category, record.category_chosen) = (before.category.clone(), true); }
    }
    let old = paths.previous().join(&record.id);         // kept, so the update can be undone
    if last.exists() {
        disk::make_parent(&old)?;
        disk::remove_tree(&old)?;
        disk::rename(&last, &old)?;
    }
    let stage = stage.keep();
    if let Err(error) = disk::make_parent(&last).and_then(|()| disk::shift(&stage, &last)) {
        let _ = disk::remove_tree(&stage);
        if old.exists() && !last.exists() && replaced { disk::rename(&old, &last)?; }
        return Err(error);
    }
    for (rel, file) in record.files.iter().filter(|(_, file)| file.hash_algorithm == "blake3") {
        let path = last.join("files").join(rel);
        let info = disk::about(&path)?;
        state.set_fingerprint(&path, info.len(), disk::changed(&info), "blake3", &file.sha)?;
    }
    Ok((record, replaced))
}

/// The ending for a picture, going by its first bytes.
pub fn picture_ending(head: &[u8]) -> &'static str {
    if head.starts_with(b"\x89PNG") { ".png" } else if head.starts_with(b"RIFF") { ".webp" } else { ".jpg" }
}

