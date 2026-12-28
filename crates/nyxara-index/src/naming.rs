//! Finds the names of the game's files. Their hashes are in the archives; the names themselves stand in the game's
//! program, in the contents of other files, or can be made from names that are known already. Every candidate is
//! hashed and counts if a file has that hash.

use nyxara_core::context::{files_in, is_rpf, Ctx, Steps};
use nyxara_core::error::{Context, Result};
use nyxara_core::hash::{joaat, name64};
use nyxara_core::names::{frames, halves, near, numbers, readings, words, Pattern};
use nyxara_core::rpf::{Archive, Entry};
use rayon::prelude::*;
use serde_json::json;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How far `build` goes.
pub struct Effort {
    /// Files in archives with more bytes are left out.
    pub largest: u64,
    /// Look into archives at all.
    pub archives: bool,
    /// Try combinations of known names.
    pub make_up: bool,
    /// Other files to look into.
    pub lists: Vec<PathBuf>,
}

/// The files of the map's squares, which exist in too many numbers to be named anywhere.
const SQUARES: [&str; 2] = ["navmesh", "coverregion"];

struct Search {
    ctx: Ctx,
    /// The hashes of all files.
    files: HashSet<u64>,
}

impl Search {
    /// Tries what `make` makes of each item. Returns the names of files.
    fn try_all<T: Sync>(&self, items: &[T], make: impl Fn(&T, &mut dyn FnMut(&str)) + Sync) -> HashSet<String> {
        items.par_iter().fold(HashSet::new, |mut found, item| {
            make(item, &mut |name| {
                if self.files.contains(&name64(name)) {
                    found.insert(name.to_string());
                }
            });
            found
        }).reduce(HashSet::new, |mut all, more| {
            all.extend(more);
            all
        })
    }

    /// Adds names to the list. Returns the new ones and says how many `what` gave.
    fn add(&mut self, what: &str, found: impl IntoIterator<Item = String>) -> Vec<String> {
        let new: Vec<String> = found.into_iter().filter(|name| self.ctx.names.add(name)).collect();
        eprintln!("{what}: {} new names", new.len());
        new
    }

    fn known(&self) -> Vec<&str> {
        self.ctx.names.all().collect()
    }
}

pub fn build(ctx: Ctx, folder: &Path, effort: &Effort) -> Result<()> {
    let list = ctx.names.path.clone().context("there is no folder for the list of names: --names can say where it goes")?;
    let archives = ctx.archives(folder)?;
    let files = archives.iter().flat_map(|archive| &archive.entries).map(|entry| entry.name).collect();
    let before = ctx.names.len();
    let mut search = Search { ctx, files };
    eprintln!("{} archives with {} different names, {before} names known", archives.len(), search.files.len());

    let mut found = read_files(&search, folder, effort, &archives)?;
    found.formats.extend(SQUARES.iter().filter_map(|kind| Pattern::printed(&format!("{kind}[%d][%d]"))));
    let mut new = search.add("in files", found.names);
    let formats: Vec<Pattern> = found.formats.into_iter().collect();
    let printed = search.try_all(&formats, |format, put| format.fill_all(put));
    new.extend(search.add("with numbers filled in", printed));

    // text tables are named after conversations, whose lines have longer names
    let [starts, _] = halves(search.known().into_iter(), 1);
    let starts = search.try_all(&starts, |start, put| put(start));
    search.add("starts of names", starts);
    let swaps = swaps(&search, &archives);
    search.add("replaced squares of the map", swaps);

    if effort.make_up {
        combine(&mut search);
        new.extend(search.known().into_iter().map(str::to_string).collect::<Vec<_>>());
        renumber(&mut search, new);
    }
    search.ctx.names.save(&list)?;
    let now = search.ctx.names.len();
    eprintln!("{} new names, {now} names in {}", now - before, list.display());
    if effort.make_up { named(&search.ctx, folder) } else { Ok(()) }
}

/// What was found in files: names of files, and texts that programs print names with.
#[derive(Default)]
struct InFiles {
    names: HashSet<String>,
    formats: HashSet<Pattern>,
}

impl InFiles {
    fn look(&mut self, search: &Search, contents: &[u8]) {
        words(contents, |word| {
            readings(word, |name| {
                if search.files.contains(&name64(name)) {
                    self.names.insert(name.to_string());
                }
                if name.contains('%') {
                    self.formats.extend(Pattern::printed(name));
                }
            });
        });
    }

    fn join(&mut self, more: InFiles) {
        self.names.extend(more.names);
        self.formats.extend(more.formats);
    }
}

fn read_files(search: &Search, folder: &Path, effort: &Effort, archives: &[Archive]) -> Result<InFiles> {
    let mut found = InFiles::default();
    for list in &effort.lists {
        found.look(search, &std::fs::read(list).with_context(|| format!("reading {}", list.display()))?);
    }
    for file in files_in(folder, true)?.into_iter().filter(|file| !is_rpf(file)) {
        // a file this large is a texture store, whose names stand at its start
        let part = if file.metadata()?.len() > 256 << 20 { 64 << 20 } else { u64::MAX };
        let mut contents = Vec::new();
        std::fs::File::open(&file)?.take(part).read_to_end(&mut contents).with_context(|| format!("reading {}", file.display()))?;
        found.look(search, &contents);
    }
    eprintln!("outside of archives: {} names", found.names.len());
    if effort.archives {
        let wanted = |entry: &&Entry| entry.kind != Some(0) && entry.size <= effort.largest;
        let files: Vec<_> = archives.iter().flat_map(|archive| archive.entries.iter().filter(wanted).map(move |entry| (archive, entry))).collect();
        let (steps, all) = (Steps::new(files.len()), Mutex::new(&mut found));
        files.par_iter().for_each(|(archive, entry)| {
            let mut found = InFiles::default();
            if let Ok(contents) = archive.read(&search.ctx.exe, entry) {
                found.look(search, &contents);
            }
            if !found.names.is_empty() || !found.formats.is_empty() {
                all.lock().unwrap().join(found);
            }
            steps.next();
        });
    }
    Ok(found)
}

/// Parts of the map can be replaced during the story. The squares of such a part are called `<part>_navmesh[x][y]`,
/// and lists called `…_swaps` have the names of the parts.
fn swaps(search: &Search, archives: &[Archive]) -> HashSet<String> {
    let squares: HashSet<(u32, u32)> = search.known().into_iter().flat_map(|name| {
        name.match_indices('[').filter_map(|(at, _)| {
            let (x, rest) = name[at + 1..].split_once("][")?;
            Some((x.parse().ok()?, rest.split_once(']')?.0.parse().ok()?))
        })
    }).collect();
    let mut parts = HashSet::new();
    for archive in archives.iter().filter(|archive| archive.label.contains("navmeshes")) {
        for entry in &archive.entries {
            if entry.kind != Some(0) && search.ctx.names.get(entry.name).is_some_and(|name| name.ends_with("_swaps")) {
                let contents = archive.read(&search.ctx.exe, entry).unwrap_or_default();
                words(&contents, |word| { parts.insert(word.to_ascii_lowercase()); });
            }
        }
    }
    let parts: Vec<String> = parts.into_iter().collect();
    search.try_all(&parts, |part, put| {
        for (x, y) in &squares {
            SQUARES.iter().for_each(|kind| put(&format!("{part}_{kind}[{x}][{y}]")));
        }
    })
}

/// Makes names from the starts and ends of others, and puts around names what others have around them.
fn combine(search: &mut Search) {
    for _ in 0..4 {
        let [starts, ends] = halves(search.known().into_iter(), 5);
        let found = search.try_all(&starts, |start, put| {
            let mut name = start.clone();
            for end in &ends {
                name.push_str(end);
                put(&name);
                name.truncate(start.len());
            }
        });
        if search.add("starts with other ends", found).len() < 1000 {
            break;
        }
    }
    for _ in 0..3 {
        let found = {
            let names = search.known();
            let frames = frames(&names, 4000);
            search.try_all(&names, |name, put| {
                let mut framed = String::new();
                for (before, after) in &frames {
                    framed.clear();
                    framed.extend([before, *name, after]);
                    put(&framed);
                }
            })
        };
        if search.add("names in the frame of others", found).len() < 200 {
            break;
        }
    }
}

/// Puts other numbers into names. `new` are those to start with; what they lead to is tried in the next round.
fn renumber(search: &mut Search, mut new: Vec<String>) {
    /// Two numbers are changed at once if so many names differ in them only.
    const GRID: usize = 4;
    /// Numbers beyond those near are tried if so many names differ in them only.
    const SERIES: usize = 20;
    let mut seen: HashMap<Pattern, usize> = HashMap::new();
    for _ in 0..4 {
        let (mut close, mut series) = (Vec::new(), Vec::new());
        for name in new.drain(..) {
            let places = numbers(&name);
            for (number, place) in places.iter().enumerate().take(6) {
                let pattern = Pattern::of(&name, std::slice::from_ref(place));
                let count = seen.entry(pattern.clone()).or_default();
                *count += 1;
                if *count == 1 {
                    close.push((pattern.clone(), vec![near(&name, place.clone(), 1000)]));
                }
                if *count == SERIES {
                    series.push(pattern);
                }
                for other in places.iter().skip(number + 1).take(2) {
                    let pattern = Pattern::of(&name, &[place.clone(), other.clone()]);
                    let count = seen.entry(pattern.clone()).or_default();
                    *count += 1;
                    if *count == GRID {
                        close.push((pattern, vec![near(&name, place.clone(), 1000), near(&name, other.clone(), 1000)]));
                    }
                }
            }
        }
        let mut found = search.try_all(&close, |(pattern, ranges), put| pattern.fill(ranges, put));
        found.extend(search.try_all(&series, |pattern, put| pattern.count_up(put)));
        new = search.add("names with other numbers", found);
        if new.is_empty() {
            break;
        }
    }
}

/// The name of the outermost archive in a label.
fn outermost(label: &str) -> &str {
    label.find(".rpf").map_or(label, |at| &label[..at + 4])
}

/// Shows for each archive on disk how many of its files have a known name, and how many of those have another short
/// hash than their name gives, so that the name must be wrong.
pub fn named(ctx: &Ctx, folder: &Path) -> Result<()> {
    let mut rows: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    let mut total = [0; 3];
    for archive in ctx.archives(folder)? {
        let names: Vec<(&Entry, &str)> = archive.entries.iter().filter_map(|entry| Some((entry, ctx.names.get(entry.name)?))).collect();
        let wrong = names.iter().filter(|(entry, name)| entry.short.is_some_and(|hash| hash != joaat(name))).count();
        let row = rows.entry(outermost(&archive.label).to_string()).or_default();
        for (at, count) in [archive.entries.len(), names.len(), wrong].into_iter().enumerate() {
            row[at] += count;
            total[at] += count;
        }
    }
    let mut out = std::io::stdout().lock();
    if !ctx.json {
        writeln!(out, "{:>9} {:>9} {:>6} {:>9}  archive", "files", "named", "%", "wrong")?;
    }
    for (label, [files, named, wrong]) in rows.into_iter().chain([("all".to_string(), total)]) {
        if ctx.json {
            writeln!(out, "{}", json!({ "archive": label, "entries": files, "named": named, "mismatch": wrong }))?;
        } else {
            writeln!(out, "{files:>9} {named:>9} {:>6.1} {wrong:>9}  {label}", named as f64 * 100.0 / files.max(1) as f64)?;
        }
    }
    Ok(())
}

/// Shows how many files without a known name each archive on disk and each type has, the most first.
pub fn unnamed(ctx: &Ctx, folder: &Path) -> Result<()> {
    let mut counts: [HashMap<String, usize>; 2] = Default::default();
    for archive in ctx.archives(folder)? {
        for entry in archive.entries.iter().filter(|entry| ctx.names.get(entry.name).is_none()) {
            let ty = match entry.kind {
                None => "file".to_string(),
                Some(ty) => ctx.exe.ext(ty).map_or_else(|| format!("type {ty}"), |ending| format!(".{ending}")),
            };
            *counts[0].entry(outermost(&archive.label).to_string()).or_default() += 1;
            *counts[1].entry(ty).or_default() += 1;
        }
    }
    let mut out = std::io::stdout().lock();
    for (what, counts) in ["archive", "type"].into_iter().zip(counts) {
        let mut rows: Vec<(String, usize)> = counts.into_iter().collect();
        rows.sort_by(|a, b| (Reverse(a.1), &a.0).cmp(&(Reverse(b.1), &b.0)));
        if !ctx.json {
            writeln!(out, "{:>9}  files without a name by {what}", "number")?;
        }
        for (name, count) in rows {
            if ctx.json { writeln!(out, "{}", json!({ what: name, "unnamed": count }))? } else { writeln!(out, "{count:>9}  {name}")? }
        }
    }
    Ok(())
}
