//! Builds new archives from the files of mods.
//!
//! A mod's files lie in folders that are called like the game's archives. In `common.rpf/data/x.txt` there is a
//! `data/x.txt` for `common.rpf`, and archives in archives are folders as well. The name tells what happens with a file:
//!
//! - A name that the archive has: the file there is replaced.
//! - Such a name with an ending more (`global.zldbmt.json`), or a folder of that name (`hud.ztd/map.png`): a form of the
//!   file there, which `back.rs` works into it.
//! - Any other name: the file is added.
//!
//! The files come in the order of the mods. One that replaces also undoes what was done before it, and forms change what
//! is there by then. Texture stores (`.ttpf`) are not archives, but mods have folders for them in the same way.
//!
//! A new archive is written next to its place and read again before it gets there.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::platform::Platform;
use nyxara_core::rpf::{Archive, Entry, Source, MAGIC};
use nyxara_core::{verify, write, Ctx};
use nyxara_engine::mods::{self, about::About};
use nyxara_formats::{awc, back, model, patch, pso, rbf, texttable, texture, ttpf};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A file of a mod: the path that it is for, and where it is.
pub type Given = (String, PathBuf);

/// The type of archives.
const ARCHIVE: Option<u8> = Some(0);

/// What is wrong with a mod's files, and what else its author should know.
#[derive(Default)]
struct Findings {
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Findings {
    fn show_warnings(&mut self) {
        self.warnings.drain(..).for_each(|warning| eprintln!("warning: {warning}"));
    }

    /// Shows the warnings, and fails if there is an error.
    fn settle(&mut self) -> Result<()> {
        self.show_warnings();
        ensure!(self.errors.is_empty(), "{}", self.errors.join("\n"));
        Ok(())
    }
}

/// The files in a folder and the folders in it. Links are not followed: what a mod has should be in its folder.
pub fn files_in(folder: &Path) -> Result<Vec<Given>> {
    fn collect(folder: &Path, before: &str, files: &mut Vec<Given>) -> Result<()> {
        for item in std::fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
            let item = item?;
            let (path, kind) = (format!("{before}{}", item.file_name().to_string_lossy()), item.file_type()?);
            if kind.is_symlink() {
                eprintln!("warning: {} is left out, because it is a link to another place", item.path().display());
            } else if kind.is_dir() {
                collect(&item.path(), &(path + "/"), files)?;
            } else {
                files.push((path, item.path()));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    collect(folder, "", &mut files)?;
    files.sort();
    Ok(files)
}

/// The files of the mod in `folder`: those that it lists, or all if it has no list. Also says which ones it does not list.
pub fn files_of(folder: &Path) -> Result<(Vec<Given>, Vec<String>)> {
    let mut files = files_in(folder)?;
    files.retain(|(path, _)| path != mods::about::FILE);
    let Some(about) = About::found(folder)? else { return Ok((files, Vec::new())) };
    let (listed, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|(path, _)| about.files().any(|file| file.eq_ignore_ascii_case(path)));
    let skipped = |(_, file): Given| format!("{} is left out, because {} does not list it", file.display(), mods::about::FILE);
    Ok((listed, others.into_iter().map(skipped).collect()))
}

/// Cuts a path in the game after the archive or store on disk that it leads into.
pub fn cut<'a>(game: &Path, path: &'a str) -> Option<(&'a str, &'a str)> {
    let end = path.rmatch_indices('/').map(|(at, _)| at).find(|&at| game.join(&path[..at]).is_file())?;
    Some((&path[..end], &path[end + 1..]))
}

fn is_store(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".ttpf")
}

/// Cuts a name before the ending of a form. `plugins` are the endings that plugins use.
fn cut_form<'a>(name: &'a str, plugins: &[&str]) -> Option<(&'a str, &'a str)> {
    let stem = patch::stem(name).or_else(|| {
        let (stem, ending) = name.rsplit_once('.')?;
        (back::is_form(ending) || plugins.contains(&ending)).then_some(stem)
    })?;
    Some((stem, &name[stem.len()..]))
}

/// The file of the game that a mod's file changes if it is a form, as far as names can tell.
pub fn form_of<'a>(path: &'a str, plugins: &[&str]) -> Option<&'a str> {
    let (stem, ending) = cut_form(path, plugins)?;
    let Some((folder, name)) = stem.rsplit_once('/') else { return Some(stem) };
    let lower = folder.to_ascii_lowercase();
    let picture = matches!(&ending.to_ascii_lowercase()[..], ".png" | ".dds");
    let textures = is_store(folder) || nyxara_core::platform::PLATFORMS.iter().any(|platform| lower.ends_with(&platform.ext("td")));
    // sounds are `003_0427cff8` or `new_door`
    let one_sound = |(number, hash): (&str, &str)| (number == "new" && !hash.contains('.')) || (number.parse::<u32>().is_ok() && u32::from_str_radix(hash, 16).is_ok());
    let sound = back::is_sound(&ending[1..]) && name.split_once('_').is_some_and(one_sound);
    Some(if name.is_empty() || sound || picture && textures { folder } else { stem })
}

/// The kinds of files that Nyxara reads, so that it can tell whether a new one is right.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Archive,
    Data,
    DataResource,
    Records,
    Texts,
    Sounds,
    Textures,
    Vertices,
    Model,
}
use Kind::*;

impl Kind {
    /// The kind of a file. `first` is the length of its first block, or 0.
    fn of(platform: &'static Platform, name: &str, contents: &[u8], first: u64) -> Option<Kind> {
        if let Some(kind) = [Archive, Data, Records, Sounds].into_iter().find(|kind| kind.starts(contents)) {
            return Some(kind);
        }
        if Texts.starts(contents) {
            return Some(if matches!(texttable::entries(contents), Ok(Some(_))) { Texts } else { DataResource });
        }
        let types = [("td", Textures), ("vert", Vertices), ("dr", Model), ("dd", Model), ("ft", Model)];
        types.into_iter().find(|(ending, _)| first > 0 && name.ends_with(&platform.ext(ending))).map(|(_, kind)| kind)
    }

    /// Whether a file starts like this kind. Some have no certain start.
    fn starts(self, contents: &[u8]) -> bool {
        match self {
            Archive => contents.starts_with(&MAGIC),
            Data => contents.starts_with(b"PSIN"),
            Records => contents.starts_with(rbf::MAGIC),
            Sounds => contents.starts_with(b"ADAT"),
            DataResource | Texts => texttable::is_table(contents),
            Textures | Vertices | Model => true,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Archive => "an archive",
            Data => "a file of game data (PSIN)",
            DataResource => "a resource with game data",
            Records => "a file of game data (RBF)",
            Texts => "a table of texts",
            Sounds => "a bank of sounds",
            Textures => "a dictionary of textures",
            Vertices => "a file of vertices",
            Model => "a model",
        }
    }

    /// Reads a file as this kind, and says how many things there are in it.
    fn count(self, platform: &'static Platform, contents: &[u8], first: u64) -> Result<usize> {
        let length = first as usize;
        Ok(match self {
            Archive => 1,
            Data | DataResource => pso::to_xml(contents, first, &pso::no_words)?.map(|_| 1).context("some of its data has an unknown form")?,
            Records => rbf::to_xml(contents).map(|_| 1)?,
            Texts => texttable::entries(contents)?.map_or(0, |texts| texts.len()),
            Sounds => awc::streams(contents)?.len(),
            Textures => texture::dictionary(platform, contents, length)?.len(),
            Vertices => model::vertex_sets(contents, length)?.len(),
            Model => model::drawables(contents, length)?.len(),
        })
    }
}

/// Why a file cannot be read as what it is. None if it can, and for all kinds that Nyxara does not know.
pub fn unreadable(platform: &'static Platform, contents: &[u8], name: &str, first: u64) -> Option<String> {
    let kind = Kind::of(platform, name, contents, first)?;
    let error = kind.count(platform, contents, first).err()?;
    Some(format!("this is {}, but it cannot be read: {error:#}", kind.name()))
}

/// The length of the first block of `entry` if it has `length` bytes. Its second block always stays as long as it is.
fn first_of(entry: &Entry, length: usize) -> u64 {
    if entry.first == 0 { 0 } else { (length as u64).saturating_sub(entry.size - entry.first) }
}

/// An archive that is only in memory.
struct Held(Vec<u8>);

impl Source for Held {
    fn bytes(&self, at: u64, count: usize) -> Result<Vec<u8>> {
        let part = usize::try_from(at).ok().and_then(|start| self.0.get(start..start.checked_add(count)?));
        Ok(part.with_context(|| format!("it ends before 0x{at:X} + 0x{count:X}"))?.to_vec())
    }
}

/// Where in an archive a mod's file goes. The numbers are those of the archive's files.
enum Way {
    Whole(usize),
    /// With its name as a form.
    Form(usize, String),
    /// Into an archive, with the rest of its path.
    Inside(usize, String),
    New,
}

/// All that happens to one file of an archive.
#[derive(Default)]
struct Work {
    /// New contents, and the path they came with.
    whole: Option<(String, Vec<u8>)>,
    forms: Vec<Given>,
    inside: Vec<Given>,
}

struct Builder<'a> {
    ctx: &'a Ctx,
    findings: Findings,
}

impl<'a> Builder<'a> {
    fn new(ctx: &'a Ctx) -> Builder<'a> {
        Builder { ctx, findings: Findings::default() }
    }

    fn error(&mut self, place: &str, what: impl std::fmt::Display) {
        self.findings.errors.push(format!("{place}: {what}"));
    }

    fn way(&self, archive: &Archive, path: &str) -> Way {
        // a name can have slashes in it, so the longest one that fits is taken
        let ends = std::iter::once(path.len()).chain(path.rmatch_indices('/').map(|(at, _)| at));
        for end in ends {
            let Some(number) = self.ctx.find(archive, &path[..end]) else { continue };
            return match path.get(end + 1..) {
                None => Way::Whole(number),
                Some(rest) if archive.is_archive(&archive.entries[number]) => Way::Inside(number, rest.to_string()),
                Some(rest) => Way::Form(number, rest.to_string()),
            };
        }
        let form = cut_form(path, &mods::plugin_endings(self.ctx));
        let form = form.and_then(|(stem, ending)| Some(Way::Form(self.ctx.find(archive, stem)?, ending.to_string())));
        form.unwrap_or(Way::New)
    }

    /// Works `files` into `archive` and writes the new one to `out`. Without `out`, or once there are errors, it only
    /// looks for errors. Returns how many files are changed or added.
    fn archive(&mut self, archive: &Archive, files: Vec<Given>, out: Option<&mut dyn Write>) -> Result<usize> {
        let exe = &self.ctx.exe;
        let mut works: BTreeMap<usize, Work> = BTreeMap::new();
        let mut changes = Vec::new();
        for (path, file) in files {
            let read = || std::fs::read(&file).with_context(|| format!("reading {}", file.display()));
            let place = format!("{}/{path}", archive.label);
            match self.way(archive, &path) {
                Way::Whole(number) => {
                    let contents = read()?;
                    self.check_whole(archive, &archive.entries[number], &contents, &place);
                    let work = works.entry(number).or_default();
                    work.whole = Some((place, contents));
                    work.forms.clear();
                }
                Way::Form(number, name) => works.entry(number).or_default().forms.push((name, file)),
                Way::Inside(number, rest) => works.entry(number).or_default().inside.push((rest, file)),
                Way::New => {
                    self.findings.warnings.push(format!("{place}: the game has no such file, so it is added. The game only reads it if something in the game names it"));
                    let (name, ty, hash32) = write::naming(exe, &path);
                    changes.push((place, write::Change { name, short: hash32, kind: ty, bytes: read()?, raw: ty == ARCHIVE, first: None }));
                }
            }
        }

        let mut count = changes.len();
        for (number, work) in works {
            let entry = &archive.entries[number];
            let name = self.ctx.name(entry);
            let mut place = format!("{}/{name}", archive.label);
            let (mut raw, mut first) = (entry.kind == ARCHIVE || archive.is_archive(entry), None);
            let bytes = match work {
                Work { whole: Some((path, _)), inside, .. } if !inside.is_empty() => {
                    self.error(&path, "there is a new archive, but also files that go into the old one. Only one of the two can be done");
                    continue;
                }
                Work { inside, .. } if !inside.is_empty() => {
                    let mut new = Vec::new();
                    count += self.archive(&archive.nested(exe, entry, &name)?, inside, out.is_some().then_some(&mut new as &mut dyn Write))?;
                    new
                }
                Work { whole: Some((path, contents)), forms, .. } if forms.is_empty() => {
                    count += 1;
                    place = path;
                    contents
                }
                Work { whole, forms, .. } => {
                    count += 1;
                    let contents = whole.map_or_else(|| archive.read(exe, entry), |(_, contents)| Ok(contents))?;
                    let target = back::Target { plugins: &self.ctx.plugins, platform: exe.platform, name: &name, contents: &contents, first: first_of(entry, contents.len()) };
                    let new = match target.change(&forms) {
                        Ok(new) => new,
                        Err(error) => {
                            self.error(&place, format!("{error:#}"));
                            continue;
                        }
                    };
                    if let Some(problem) = unreadable(exe.platform, &new, &name, first_of(entry, new.len())) {
                        self.error(&place, format!("the new file would be broken: {problem}"));
                        continue;
                    }
                    raw = false;
                    first = (entry.first > 0).then(|| first_of(entry, new.len()));
                    new
                }
            };
            changes.push((place, write::Change { name: entry.name, short: entry.short, kind: entry.kind, bytes, raw, first: first }));
        }

        match out {
            None => self.try_out(archive, changes),
            Some(out) if self.findings.errors.is_empty() => write::rebuild(exe, archive, changes.into_iter().map(|(_, change)| change).collect(), out)?,
            Some(_) => {}
        }
        Ok(count)
    }

    /// Looks for changes that could not be written.
    fn try_out(&mut self, archive: &Archive, changes: Vec<(String, write::Change)>) {
        let exe = &self.ctx.exe;
        let some = |changes: &[(String, write::Change)]| write::check(exe, archive, changes.iter().map(|(_, change)| change.clone()).collect());
        let Err(together) = some(&changes) else { return };
        // whose fault is it: the archive's, one file's, or only that of all together?
        if let Err(error) = some(&[]) {
            return self.error(&archive.label, format!("{error:#}"));
        }
        let before = self.findings.errors.len();
        for change in &changes {
            if let Err(error) = some(std::slice::from_ref(change)) {
                self.error(&change.0, format!("{error:#}"));
            }
        }
        if self.findings.errors.len() == before {
            self.error(&archive.label, format!("{together:#}"));
        }
    }

    /// Looks for mistakes in a file that is to replace `entry`. The game would not notice them before it reads the file.
    fn check_whole(&mut self, archive: &Archive, entry: &Entry, new: &[u8], place: &str) {
        let (platform, name) = (self.ctx.exe.platform, self.ctx.name(entry));
        let old = archive.read(&self.ctx.exe, entry).ok();
        let kind = old.as_deref().and_then(|old| Kind::of(platform, &name, old, entry.first));
        if let (Some(old), Some(kind)) = (old, kind) {
            let first = first_of(entry, new.len());
            let other = !kind.starts(new) || kind == DataResource && Kind::of(platform, &name, new, first) == Some(Texts);
            if other {
                self.error(place, format!("the game has {} here, but the new file is something else", kind.name()));
            } else if kind == Archive {
                let source = Arc::new(Held(new.to_vec()));
                let new = Archive::inside(&self.ctx.exe, name.clone(), 0..new.len() as u64, source, Path::new(""));
                self.check_archive(new, place);
            } else if kind.count(platform, &old, entry.first).is_ok_and(|count| count > 0) {
                match kind.count(platform, new, first) {
                    Ok(0) => self.error(place, format!("the game has {} here, but there is nothing in the new one", kind.name())),
                    Ok(_) => {}
                    Err(error) => self.error(place, format!("the game has {} here, but the new file cannot be read as one: {error:#}", kind.name())),
                }
            }
        }
        if entry.first > 0 {
            let second = entry.size - entry.first;
            let first = (new.len() as u64).checked_sub(second).filter(|first| *first >= 16 && first % 16 == 0);
            if first.is_none() {
                self.error(place, format!("the second part of this file has to stay {second} bytes long, which does not fit a file of {} bytes", new.len()));
            }
            if name.ends_with(&platform.ext("td")) {
                self.findings.warnings.push(format!("{place}: this replaces all textures of the dictionary. A folder of this name can have single ones as .png or .dds"));
            }
        }
    }

    /// Looks for mistakes in an archive that comes with a mod, and in the archives in it.
    fn check_archive(&mut self, archive: Result<Archive>, place: &str) {
        let archive = match archive {
            Ok(archive) => archive,
            Err(error) => return self.error(place, format!("{error:#}")),
        };
        let missing: Vec<&Entry> = archive.entries.iter().filter(|entry| entry.at + entry.stored > archive.len).collect();
        if let Some(first) = missing.first() {
            return self.error(place, format!("the end of this archive is missing, and with it {} of its files, such as {}", missing.len(), self.ctx.name(first)));
        }
        for problem in verify::toc(&self.ctx.names, &archive) {
            self.error(place, problem);
        }
        for entry in archive.entries.iter().filter(|entry| archive.is_archive(entry)) {
            let name = self.ctx.name(entry);
            self.check_archive(archive.nested(&self.ctx.exe, entry, &name), &format!("{place}/{name}"));
        }
    }

    /// The same as `archive` for a texture store.
    fn store(&mut self, store: &Path, path: &str, files: Vec<Given>, out: Option<&Path>) -> Result<usize> {
        let count = files.len();
        let store = ttpf::Store::open(store).with_context(|| format!("reading {path}"))?;
        for (name, _) in files.iter().filter(|(name, _)| name.contains('/')) {
            self.error(&format!("{path}/{name}"), "a texture store has no folders, only textures as .png or .dds");
        }
        let (edits, errors) = ttpf::edits(&store, &files);
        errors.iter().for_each(|error| self.error(path, error));
        if let Some(out) = out.filter(|_| self.findings.errors.is_empty()) {
            save(out, |out| ttpf::write(&store, &edits, out))?;
            ttpf::read_back(out, &edits).with_context(|| format!("checking the new {path}"))?;
        }
        Ok(count)
    }

    /// Does one of the `jobs`.
    fn job(&mut self, game: &Path, job: Job, out: Option<&Path>) -> Result<usize> {
        let place = game.join(&job.path);
        if is_store(&job.path) {
            return self.store(&place, &job.path, job.files, out);
        }
        let archive = Archive::open(&self.ctx.exe, &place)?;
        let Some(out) = out else { return self.archive(&archive, job.files, None) };
        let mut count = 0;
        save(out, |file| {
            count = self.archive(&archive, job.files, Some(file))?;
            Ok(())
        })?;
        if self.findings.errors.is_empty() {
            write::read_back(&self.ctx.exe, out)?;
        }
        Ok(count)
    }
}

/// Writes a file that is on the disk for sure in the end.
fn save(path: &Path, write: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<()> {
    let mut out = BufWriter::new(File::create(path).with_context(|| format!("writing {}", path.display()))?);
    write(&mut out)?;
    let done = out.into_inner().map_err(|error| error.into_error()).and_then(|file| file.sync_all());
    done.with_context(|| format!("writing {}", path.display()))
}

/// An archive or a store that files go into, by its path in the game. The files have the rest of their paths.
struct Job {
    path: String,
    files: Vec<Given>,
}

/// Sorts files by where they go. Also says which ones go nowhere.
fn jobs(game: &Path, files: Vec<Given>) -> (Vec<Job>, Vec<String>) {
    let (mut jobs, mut lost) = (BTreeMap::<String, Job>::new(), Vec::new());
    for (path, file) in files {
        let Some((archive, rest)) = cut(game, &path) else {
            lost.push(nowhere(&file));
            continue;
        };
        // Windows does not tell large letters from small ones, so these are the same
        let job = jobs.entry(archive.to_ascii_lowercase()).or_insert_with(|| Job { path: archive.to_string(), files: Vec::new() });
        job.files.push((rest.to_string(), file));
    }
    (jobs.into_values().collect(), lost)
}

pub fn nowhere(file: &Path) -> String {
    format!("{} is left out, because it is not in a folder that is called like an archive or a texture store of the game", file.display())
}

const NOTHING: &str = "none of the files is in a folder that is called like an archive or a texture store of the game, so there is nothing to do";

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(ending);
    path.into()
}

/// The endings of files that are only there during a change.
pub const DRAFT: &str = ".partial";
pub const ASIDE: &str = ".old";

/// Where a file is while a new one is in its place that may not stay.
pub fn aside(path: &Path) -> PathBuf {
    with_ending(path, ASIDE)
}

/// Undoes that there is something new in the place of `path`. `had` says whether something was there before.
pub fn restore(path: &Path, had: bool) -> std::io::Result<()> {
    let old = aside(path);
    match (old.is_file(), path.is_file()) {
        (true, _) => mods::patient(|| std::fs::rename(&old, path)),
        (false, true) if !had => mods::patient(|| std::fs::remove_file(path)),
        _ => Ok(()),
    }
}

/// A new archive or store that is complete, but not in its place yet. If it is given up, its file goes away, and the
/// folders that are empty then.
pub struct Draft {
    /// Its path in the game.
    pub path: String,
    folder: PathBuf,
    files: usize,
}

impl Draft {
    fn goal(&self) -> PathBuf {
        self.folder.join(&self.path)
    }

    fn file(&self) -> PathBuf {
        with_ending(&self.goal(), DRAFT)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.file());
        let goal = self.goal();
        let folders = goal.ancestors().skip(1).take_while(|folder| folder.starts_with(&self.folder));
        folders.map_while(|folder| std::fs::remove_dir(folder).ok()).for_each(drop);
    }
}

/// Builds all archives and stores that `files` go into, for the folder `out`. If one fails, nothing is left of the others.
pub fn build(ctx: &Ctx, game: &Path, files: Vec<Given>, out: &Path) -> Result<Vec<Draft>> {
    let (jobs, lost) = jobs(game, files);
    lost.iter().for_each(|lost| eprintln!("warning: {lost}"));
    ensure!(!jobs.is_empty(), NOTHING);
    let mut drafts = Vec::new();
    for job in jobs {
        let mut draft = Draft { path: job.path.clone(), folder: out.to_path_buf(), files: 0 };
        let goal = draft.goal();
        let same = goal.canonicalize().is_ok_and(|goal| game.join(&job.path).canonicalize().is_ok_and(|own| own == goal));
        ensure!(!same, "{} is the game's own file: new archives have to go into another folder", goal.display());
        std::fs::create_dir_all(goal.parent().unwrap_or(out)).with_context(|| format!("making the folder for {}", goal.display()))?;
        let mut builder = Builder::new(ctx);
        let built = builder.job(game, job, Some(&draft.file()));
        // the draft has to be known by now, so that its file goes away
        draft.files = *built.as_ref().unwrap_or(&0);
        drafts.push(draft);
        builder.findings.show_warnings();
        built?;
        builder.findings.settle()?;
    }
    Ok(drafts)
}

/// Puts all drafts in their places, or none. What was there is put aside, for the caller to remove or to restore.
pub fn put(ctx: &Ctx, drafts: Vec<Draft>) -> Result<Vec<String>> {
    let mut had = Vec::new();
    for draft in &drafts {
        let goal = draft.goal();
        had.push(goal.is_file());
        let put_aside = if goal.is_file() { mods::patient(|| std::fs::rename(&goal, aside(&goal))) } else { Ok(()) };
        if let Err(error) = put_aside.and_then(|_| mods::patient(|| std::fs::rename(draft.file(), &goal))) {
            for (draft, had) in drafts.iter().zip(had) {
                let _ = restore(&draft.goal(), had);
            }
            return Err(error).with_context(|| format!("replacing {}", goal.display()));
        }
    }
    for draft in &drafts {
        let goal = draft.goal();
        if ctx.json {
            println!("{}", json!({ (if is_store(&draft.path) { "store" } else { "archive" }): draft.path, "written": goal, "files": draft.files }));
        } else {
            println!("{}: {} files are new, written to {}", draft.path, draft.files, goal.display());
        }
    }
    Ok(drafts.iter().map(|draft| draft.path.clone()).collect())
}

/// Builds the archives that the mod in `folder` changes, without installing it.
pub fn pack(ctx: &Ctx, game: &Path, folder: &Path, out: &Path) -> Result<()> {
    let (files, skipped) = files_of(folder)?;
    skipped.iter().for_each(|skipped| eprintln!("warning: {skipped}"));
    ensure!(!files.is_empty(), "there are no files in {}", folder.display());
    for path in put(ctx, build(ctx, game, files, out)?)? {
        let _ = std::fs::remove_file(aside(&out.join(path)));
    }
    Ok(())
}

/// Says all that is wrong with the mod in `folder`, without writing anything. `mods` is the folder that it should go into.
pub fn check(ctx: &Ctx, game: &Path, folder: &Path, mods: Option<&Path>) -> Result<()> {
    let (files, skipped) = files_of(folder)?;
    ensure!(!files.is_empty(), "there are no files in {}", folder.display());
    let count = files.len();
    let (jobs, lost) = jobs(game, files);
    let mut builder = Builder::new(ctx);
    let findings = &mut builder.findings;
    findings.warnings.extend(skipped);
    if let Some(about) = About::found(folder)? {
        let version = mods::game_build(game)?;
        if about.build() != version {
            findings.warnings.push(format!("the mod is for version {} of the game, and this is {version}", about.build()));
        }
    }
    findings.warnings.extend(mods.and_then(mods::no_loader));
    findings.warnings.extend(lost);
    if jobs.is_empty() {
        findings.errors.push(NOTHING.to_string());
    }
    for job in jobs {
        builder.job(game, job, None)?;
    }
    let mut findings = builder.findings;
    let errors = findings.errors.len();
    if ctx.json {
        println!("{}", json!({ "files": count, "errors": findings.errors, "warnings": findings.warnings }));
    } else {
        println!("{count} files, {errors} errors, {} warnings", findings.warnings.len());
        findings.show_warnings();
        findings.errors.iter().for_each(|error| eprintln!("error: {error}"));
    }
    if errors > 0 {
        bail!("the mod has {errors} errors");
    }
    Ok(())
}

#[cfg(test)]
#[path = "pack/tests.rs"]
pub mod tests;
