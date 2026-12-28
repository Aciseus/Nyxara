//! What every task works with (`Ctx`): the game's program, which has the keys, the list of names and the plugins.
//! Also the two kinds of paths: those that lead into archives, and those of files made from the game's names.
//!
//! A path into an archive starts with the archive's own and goes on with names of files in it, archives in archives
//! included: `levels.rpf/vehicles.rpf/picador.zft`. A file without a known name goes by its hash in 16 digits.

use nyxara_core::error::{bail, Result};
use nyxara_core::exe::Exe;
use nyxara_core::hash::name64;
use nyxara_core::names::Names;
use nyxara_core::plugin::{self, Plugin};
use nyxara_core::rpf::{Archive, Entry};
use nyxara_core::short::Short;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub struct Ctx {
    pub exe: Exe,
    /// The file `exe` was read from.
    pub program: PathBuf,
    pub names: Names,
    /// Names of the short hashes inside files.
    pub short: Short,
    pub plugins: Vec<Plugin>,
    /// Print lists and reports as JSON.
    pub json: bool,
    /// How many archives could not be opened so far. Each was reported.
    pub failed: AtomicUsize,
}

/// The path leads to nothing in an archive. Other errors on the way there are of other types.
#[derive(Debug)]
pub struct NoEntry {
    name: String,
    inside: String,
}

impl std::error::Error for NoEntry {}

impl std::fmt::Display for NoEntry {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "there is no {} in {}", self.name, self.inside)
    }
}

/// Where a path into an archive leads.
pub struct Found {
    /// The archives on the way, each with the entry that is the next one.
    pub outer: Vec<(Archive, Entry)>,
    pub archive: Archive,
    /// None: the path is that of `archive` itself.
    pub entry: Option<Entry>,
}

impl Ctx {
    /// Without names and plugins.
    pub fn new(exe: Exe) -> Ctx {
        Ctx { exe, program: PathBuf::new(), names: Names::default(), short: Short::default(), plugins: Vec::new(), json: false, failed: AtomicUsize::new(0) }
    }

    /// The names of the short hashes inside files: the words in the game's program, and what the list beside that of the names has.
    pub fn words(&self) -> Result<HashMap<u32, String>> {
        let mut known = nyxara_core::names::program_words(&self.program)?;
        for name in self.short.all(false) { known.entry(nyxara_core::hash::joaat(name)).or_insert_with(|| name.to_string()); }
        for (hash, name) in self.short.exact() { known.entry(hash).or_insert_with(|| name.to_string()); }
        Ok(known)
    }

    /// Loads the plugins. They are programs, so they come from Nyxara's own folder or the one the player names, and
    /// it is said that they are there.
    pub fn load_plugins(&mut self) {
        let named = std::env::var_os("NYXARA_PLUGINS").map(PathBuf::from);
        let Some(folder) = named.or_else(|| Some(Names::data_dir()?.join("plugins"))) else { return };
        self.plugins = plugin::load(&folder);
        if !self.plugins.is_empty() {
            let names: Vec<&str> = self.plugins.iter().map(|plugin| &plugin.name[..]).collect();
            eprintln!("nyxara: using these programs from {} as plugins: {}", folder.display(), names.join(", "));
        }
    }

    /// The ending of the file's type, without its dot.
    pub fn ending(&self, entry: &Entry) -> Option<&str> {
        self.exe.ext(entry.kind?)
    }

    /// What the file is called: its name or hash, with the ending of its type.
    pub fn name(&self, entry: &Entry) -> String {
        let mut name = self.names.get(entry.name).map_or_else(|| format!("{:016x}", entry.name), str::to_string);
        if let Some(ending) = self.ending(entry) {
            name.extend([".", ending]);
        }
        name
    }

    /// The number of the file in `archive` that `name` means: as `name` gives it, or without the type's ending.
    /// With an ending that is a type's, only a file of that type is meant, for others can have the same name.
    pub fn find(&self, archive: &Archive, name: &str) -> Option<usize> {
        let name = name.to_ascii_lowercase();
        let typed = name.rsplit_once('.').filter(|(_, ending)| (0..=u8::MAX).any(|ty| self.exe.ext(ty) == Some(ending)));
        let (stem, ending) = typed.map_or((&name[..], None), |(stem, ending)| (stem, Some(ending)));
        let hashes = [Some(name64(stem)), hash_digits(stem)];
        archive.entries.iter().position(|entry| hashes.contains(&Some(entry.name)) && ending.is_none_or(|ending| self.ending(entry) == Some(ending)))
    }

    /// Follows a path into an archive.
    pub fn follow(&self, path: &str) -> Result<Found> {
        let (file, names) = split(path)?;
        let mut archive = Archive::open(&self.exe, &file)?;
        let (mut outer, mut names) = (Vec::new(), &names[..]);
        while !names.is_empty() {
            let missing = |names: &[&str], inside: String| NoEntry { name: names.join("/"), inside };
            // a name can have slashes in it, so the longest one that fits is taken
            let found = (1..=names.len()).rev().find_map(|count| Some((count, self.find(&archive, &names[..count].join("/"))?)));
            let Some((count, number)) = found else { bail!(missing(names, archive.label)) };
            names = &names[count..];
            let entry = archive.entries[number].clone();
            if archive.is_archive(&entry) {
                let inner = archive.nested(&self.exe, &entry, &self.name(&entry))?;
                outer.push((std::mem::replace(&mut archive, inner), entry));
            } else if names.is_empty() {
                return Ok(Found { outer, archive, entry: Some(entry) });
            } else {
                bail!(missing(names, self.name(&entry)));
            }
        }
        Ok(Found { outer, archive, entry: None })
    }

    /// The archive that a path leads to or into, and the file in it, unless the path is that of the archive.
    pub fn open(&self, path: &str) -> Result<(Archive, Option<Entry>)> {
        self.follow(path).map(|found| (found.archive, found.entry))
    }

    /// The archive that the path is that of.
    pub fn open_archive(&self, path: &str) -> Result<Archive> {
        match self.open(path)? {
            (archive, None) => Ok(archive),
            _ => bail!("{path} is a file in an archive, not an archive"),
        }
    }

    /// The contents of the file in an archive that a path leads to.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        match self.open(path)? {
            (archive, Some(entry)) => archive.read(&self.exe, &entry),
            _ => bail!("{path} is an archive, not a file in one"),
        }
    }

    /// `archive` and all archives in it, in the order of their files. Those that do not open are reported.
    pub fn with_inner(&self, archive: Archive) -> Vec<Archive> {
        let inner: Vec<Vec<Archive>> = archive.entries.par_iter().filter(|entry| archive.is_archive(entry)).map(|entry| {
            let name = self.name(entry);
            let opened = self.reported(&format!("{}/{name}", archive.label), archive.nested(&self.exe, entry, &name));
            opened.map_or_else(Vec::new, |inner| self.with_inner(inner))
        }).collect();
        std::iter::once(archive).chain(inner.into_iter().flatten()).collect()
    }

    /// Every archive in `folder` and the folders in it, with those inside the archives.
    pub fn archives(&self, folder: &Path) -> Result<Vec<Archive>> {
        let files = files_in(folder, true)?;
        let opened: Vec<Vec<Archive>> = files.par_iter().filter(|file| is_rpf(file)).map(|file| {
            let label = file.strip_prefix(folder).unwrap_or(file).to_string_lossy().replace('\\', "/");
            let archive = self.reported(&label, Archive::open(&self.exe, file));
            archive.map_or_else(Vec::new, |archive| self.with_inner(Archive { label, ..archive }))
        }).collect();
        Ok(opened.into_iter().flatten().collect())
    }

    /// The archives at `path`, a folder or an archive.
    pub fn all(&self, path: &Path) -> Result<Vec<Archive>> {
        if path.is_dir() { self.archives(path) } else { Ok(self.with_inner(Archive::open(&self.exe, path)?)) }
    }

    fn reported(&self, label: &str, archive: Result<Archive>) -> Option<Archive> {
        archive.inspect_err(|error| {
            eprintln!("{label}: {error:#}");
            self.failed.fetch_add(1, Ordering::Relaxed);
        }).ok()
    }
}

/// Shows how far a task is, every so many steps.
pub struct Steps {
    done: AtomicUsize,
    all: usize,
}

impl Steps {
    pub fn new(all: usize) -> Steps {
        Steps { done: AtomicUsize::new(0), all }
    }

    pub fn next(&self) {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        if done % 500 == 0 {
            eprintln!("progress {done} {}", self.all);
        }
    }
}

/// The number in a text of 16 hex digits.
pub fn hash_digits(text: &str) -> Option<u64> {
    (text.len() == 16).then(|| u64::from_str_radix(text, 16).ok())?
}

pub fn is_rpf(file: &Path) -> bool {
    file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("rpf"))
}

/// The files in `folder`, sorted, and if wanted those in the folders in it.
pub fn files_in(folder: &Path, deep: bool) -> Result<Vec<PathBuf>> {
    use nyxara_core::error::Context;
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(&folder).with_context(|| format!("reading {}", folder.display()))? {
            let path = file?.path();
            match path.is_dir() {
                true if deep => folders.push(path),
                true => {}
                false => files.push(path),
            }
        }
    }
    files.sort_unstable();
    Ok(files)
}

/// The file on disk that a path starts with, and the names after it. The path is cut at a slash and otherwise left
/// as it is, so that every form Windows knows is possible, `\\?\C:\…` too.
pub fn split(path: &str) -> Result<(PathBuf, Vec<&str>)> {
    let slashes = path.char_indices().filter(|(_, letter)| matches!(letter, '/' | '\\')).map(|(at, _)| at);
    match slashes.chain([path.len()]).find(|&at| Path::new(&path[..at]).is_file()) {
        Some(end) => Ok((path[..end].into(), path[end..].split(['/', '\\']).filter(|name| !name.is_empty()).collect())),
        None => bail!("{path}: no archive file in this path"),
    }
}

/// A name from the game as a path for a file: one that stays in the folder it is put in, whatever the name is, and
/// that Windows does not take for another. Slashes separate folders; what cannot be in a file name becomes `_`.
pub fn safe(name: &str) -> String {
    let parts: Vec<String> = name.split(['/', '\\']).filter(|part| !part.is_empty()).map(safe_part).collect();
    if parts.is_empty() { "_".to_string() } else { parts.join("/") }
}

fn safe_part(part: &str) -> String {
    let mut safe: String = part.chars().map(|letter| if letter < ' ' || matches!(letter, '\x7F'..='\u{9F}' | '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { letter }).collect();
    // Windows would leave dots and spaces at the end away, and with them the part itself if it is `..`
    let end = safe.trim_end_matches([' ', '.']).len();
    let cut = safe.split_off(end);
    safe.extend(cut.chars().map(|_| '_'));
    // these are devices, with any ending
    let stem = safe.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = stem.strip_prefix("COM").or(stem.strip_prefix("LPT")).is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit());
    if numbered || matches!(&stem[..], "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        safe.insert(0, '_');
    }
    safe
}

/// Makes sure that this run writes `file` for `name` only. Two names can come out as the same file, since `safe`
/// changes them and Windows does not tell large letters from small ones; the second one is refused then.
pub fn claim(file: &Path, name: &str) -> Result<()> {
    static OWNERS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut owners = OWNERS.lock().unwrap_or_else(|broken| broken.into_inner());
    let owner = owners.get_or_insert_default().entry(file.to_string_lossy().to_lowercase()).or_insert_with(|| name.to_string());
    if owner != name {
        bail!("{name} is not written: its file would be {}, which is already that of {owner}", file.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nyxara_core::context::*;
    use std::path::Component;

    #[test]
    fn names_become_paths_that_stay_in_their_folder() {
        for (name, path) in [
            ("common.rpf/data/x.xml", "common.rpf/data/x.xml"), ("", "_"), ("a:b?", "a_b_"), ("x. ", "x__"), ("a\tb", "a_b"),
            ("a/./b//c", "a/_/b/c"), (r"..\..\up", "__/__/up"), (r"\\server\x", "server/x"), (r"C:\x.dll", "C_/x.dll"),
            ("con", "_con"), ("data/nul.txt", "data/_nul.txt"), ("LPT1", "_LPT1"), ("lpt10", "lpt10"), ("console", "console"),
        ] {
            assert_eq!(safe(name), path, "{name}");
            assert!(Path::new(&safe(name)).components().all(|part| matches!(part, Component::Normal(_))), "{name}");
        }
    }

    #[test]
    fn one_file_is_not_written_for_two_names() {
        let folder = Path::new("claims");
        claim(&folder.join("a_b"), "a:b").unwrap();
        claim(&folder.join("a_b"), "a:b").unwrap();
        claim(&folder.join("c"), "c").unwrap();
        let refused = claim(&folder.join("A_B"), "a_b").unwrap_err().to_string();
        assert!(refused.starts_with("a_b is not written") && refused.ends_with("already that of a:b"), "{refused}");
    }

    #[test]
    fn paths_are_split_after_the_archive() {
        let file = std::env::temp_dir().join(format!("nyxara-split-{}.rpf", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let whole = file.canonicalize().unwrap(); // starts with \\?\ on Windows
        for path in [format!("{}/a/b.txt", file.display()), format!("{}\\a//b.txt/", whole.display())] {
            let (found, names) = split(&path).unwrap();
            assert_eq!((found.canonicalize().unwrap(), names), (whole.clone(), vec!["a", "b.txt"]));
        }
        std::fs::remove_file(&file).unwrap();
        assert!(split(&format!("{}/a", file.display())).is_err());
    }
}
