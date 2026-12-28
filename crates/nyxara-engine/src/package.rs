//! The tasks that look at many archives at once: the stored index of a game and searches in it, finding files by their
//! contents, and comparing two versions.

use nyxara_core::context::{hash_digits, Ctx};
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::hash::name64;
use nyxara_core::kind;
use nyxara_core::names::fits;
use nyxara_core::rpf::Archive;
use nyxara_engine::listing::readable;
use nyxara_engine::mods;
use nyxara_index::query::Query;
use nyxara_index::search;
use nyxara_index::update::{update, Plan};
use rayon::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};

/// A file in an archive.
#[derive(Clone, PartialEq)]
pub struct Row {
    pub digest: Option<u64>,
    pub stored: u64,
    pub size: u64,
    pub path: String,
}

fn rows(ctx: &Ctx, archives: &[Archive]) -> Vec<Row> {
    let row = |archive: &Archive, entry: &nyxara_core::rpf::Entry| Row {
        path: format!("{}/{}", archive.label, ctx.name(entry)), size: entry.size, stored: entry.stored, digest: entry.digest,
    };
    archives.iter().flat_map(|archive| archive.entries.iter().map(move |entry| row(archive, entry))).collect()
}

/// Which index a task uses.
#[derive(clap::Args)]
pub struct Stored {
    /// The file of the index. Without it: one for each game, next to the list of file names
    #[arg(long = "index", value_name = "FILE")]
    file: Option<PathBuf>,
}

impl Stored {
    fn file(self, ctx: &Ctx, game: &Path) -> Result<PathBuf> {
        self.file.map_or_else(|| {
            let place = ctx.names.path.as_ref().and_then(|list| list.parent()).context("there is no folder for an index: --index can say where it is")?;
            Ok(place.join("index").join(format!("{:016x}.db", name64(&game.to_string_lossy()))))
        }, Ok)
    }
}

/// What `index` reads.
#[derive(clap::Args)]
pub struct Reading {
    /// The folder of the game
    game: PathBuf,
    /// Only these archives, by their path in the game or their name. Without any: all that are new or different
    #[arg(value_name = "ARCHIVE")]
    archives: Vec<String>,
    /// Read all of it again
    #[arg(long = "again")]
    again: bool,
    /// A folder in the game's that is not part of it, such as one with mods
    #[arg(long = "without", value_name = "FOLDER")]
    without: Option<PathBuf>,
    /// A file with a regular expression: archives that it fits are read first. It can be changed meanwhile
    #[arg(long = "first", value_name = "FILE")]
    first: Option<PathBuf>,
    #[command(flatten)]
    stored: Stored,
}

impl Reading {
    pub fn game(&self) -> &Path {
        &self.game
    }
}

/// The whole path of a folder, without following links.
fn whole(folder: &Path) -> Result<PathBuf> {
    std::path::absolute(folder).with_context(|| format!("finding {}", folder.display()))
}

/// Brings the index of a game up to date. How far it is goes to the error output, `reading <share of 1> <what it is at>`.
pub fn index(ctx: &Ctx, reading: Reading) -> Result<()> {
    let game = whole(&reading.game)?;
    let file = reading.stored.file(ctx, &game)?;
    let plan = Plan { game: &game, without: reading.without.as_deref(), only: &reading.archives, again: reading.again, first: reading.first.as_deref() };
    let totals = update(ctx, &file, &plan, &|share, text| eprintln!("reading {share:.4} {text}"))?;
    for (path, problem) in &totals.failed {
        eprintln!("{path}: {problem}");
    }
    if ctx.json {
        println!("{}", json!({ "index": file, "read": totals.read, "archives": totals.archives, "entries": totals.files, "named": totals.named, "texts": totals.texts, "failed": totals.failed }));
    } else {
        println!("{} archives read, {} could not be. The index has {} files, {} of them with a known name, and {} texts from {} archives: {}",
            totals.read, totals.failed.len(), totals.files, totals.named, totals.texts, totals.archives, file.display());
    }
    Ok(())
}

/// What `search` looks for.
#[derive(clap::Args)]
pub struct Wanted {
    /// The folder of the game
    game: PathBuf,
    /// Parts of names: "a|b" is one of the two, "w_*.zdr" a whole name, "/^w_.*hi$/" a regular expression. Also type:model,
    /// in:packs, size:>1mb and is:unnamed
    words: String,
    /// Only files in archives or folders with this in their path
    #[arg(long = "archive", value_name = "PART")]
    archives: Vec<String>,
    /// No more files than this
    #[arg(long = "limit", value_name = "FILES", default_value = "100")]
    most: usize,
    /// As a table with the size and sort of each file
    #[arg(long = "pretty", conflicts_with = "json")]
    table: bool,
    /// Look in what the game says and shows, not in the names of its files
    #[arg(long = "texts", conflicts_with_all = ["archives", "table"])]
    texts: bool,
    #[command(flatten)]
    stored: Stored,
}

pub fn search(ctx: &Ctx, wanted: Wanted) -> Result<()> {
    let file = wanted.stored.file(ctx, &whole(&wanted.game)?)?;
    ensure!(file.is_file(), "this game has not been read yet. `index` with its folder does that once, then searches take no time");
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if wanted.texts {
        for [path, language, key, label, text] in search::texts(&file, &wanted.words, &[], wanted.most)? {
            if ctx.json {
                writeln!(out, "{}", json!({ "path": path, "language": language, "key": key, "label": label, "text": text }))?;
            } else {
                writeln!(out, "{path}\t{}\t{}", if label.is_empty() { &key } else { &label }, text.replace('\n', " "))?;
            }
        }
        return Ok(out.flush()?);
    }
    let mut query = Query::read(&wanted.words)?;
    query.within.extend(wanted.archives.iter().map(|part| part.replace('\\', "/")));
    let (hits, more) = search::files(&file, &query, "", wanted.most)?;
    if wanted.table {
        writeln!(out, "{:>10}  {:<12} NAME", "SIZE", "SORT")?;
    }
    for hit in &hits {
        let path = format!("{}/{}", hit.folder, hit.name);
        let sort = kind::of(Some(&hit.ending[..]).filter(|ending| !ending.is_empty()), &hit.name);
        if ctx.json {
            writeln!(out, "{}", json!({ "path": path, "type": hit.ending, "sort": sort, "size": hit.size, "stored": hit.stored, "offset": hit.at, "hash": hit.hash, "named": hit.known }))?;
        } else if wanted.table {
            writeln!(out, "{:>10}  {:<12} {path}", readable(hit.size), sort.unwrap_or("-"))?;
        } else {
            writeln!(out, "{path}")?;
        }
    }
    out.flush()?;
    if more && !ctx.json {
        eprintln!("There are more. --limit shows them.");
    }
    Ok(())
}

pub fn find(ctx: &Ctx, folder: &Path, pattern: &str) -> Result<()> {
    // the pattern can be for the name alone or for the whole path
    let name = |path: &str| path.rfind(".rpf/").map_or(0, |at| at + 5);
    show(ctx, rows(ctx, &ctx.archives(folder)?).into_iter().map(|row| row.path).filter(|path| fits(pattern, &path[name(path)..]) || fits(pattern, path)))
}

fn show(ctx: &Ctx, paths: impl Iterator<Item = String>) -> Result<()> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for path in paths {
        if ctx.json { writeln!(out, "{}", json!({ "path": path }))? } else { writeln!(out, "{path}")? }
    }
    Ok(out.flush()?)
}

pub fn grep(ctx: &Ctx, place: &Path, text: &str, ignore_case: bool, largest: u64) -> Result<()> {
    let archives = ctx.all(place)?;
    let files: Vec<_> = archives.iter().flat_map(|archive| archive.entries.iter().map(move |entry| (archive, entry))).filter(|(_, entry)| entry.kind != Some(0) && entry.size <= largest).collect();
    let mut found: Vec<String> = files.par_iter().filter_map(|(archive, entry)| {
        let contents = archive.read(&ctx.exe, entry).ok()?;
        contains(&contents, text.as_bytes(), ignore_case).then(|| format!("{}/{}", archive.label, ctx.name(entry)))
    }).collect();
    found.sort_unstable();
    if !ctx.json {
        eprintln!("{} files", found.len());
    }
    show(ctx, found.into_iter())
}

fn contains(contents: &[u8], text: &[u8], ignore_case: bool) -> bool {
    contents.windows(text.len().max(1)).any(|part| if ignore_case { part.eq_ignore_ascii_case(text) } else { part == text }) || text.is_empty()
}

/// What is different between two versions.
#[derive(Default)]
pub struct Diff {
    /// before and after
    pub changed: Vec<(Row, Row)>,
    pub removed: Vec<Row>,
    pub added: Vec<Row>,
}

impl Diff {
    /// Files count as the same by their digest, or if one has none, by their stored size.
    pub fn new(old: Vec<Row>, new: Vec<Row>) -> Diff {
        let mut diff = Diff::default();
        let mut both: BTreeMap<String, [Option<Row>; 2]> = BTreeMap::new();
        for (version, rows) in [old, new].into_iter().enumerate() {
            for row in rows {
                let path = row.path.clone();
                both.entry(path).or_default()[version] = Some(row);
            }
        }
        for versions in both.into_values() {
            match versions {
                [Some(old), Some(new)] => {
                    let same = if old.digest.is_some() && new.digest.is_some() { old.digest == new.digest } else { old.stored == new.stored };
                    if !same || old.size != new.size {
                        diff.changed.push((old, new));
                    }
                }
                [Some(old), None] => diff.removed.push(old),
                [None, Some(new)] => diff.added.push(new),
                [None, None] => {}
            }
        }
        diff
    }

    /// How many of the added files go by their hash, for want of a name.
    fn unnamed(&self) -> usize {
        let name = |row: &Row| row.path.rsplit('/').next().and_then(|name| hash_digits(name.split('.').next()?));
        self.added.iter().filter(|row| name(row).is_some()).count()
    }

    /// Each file with what happened to it, the added ones first.
    fn lines(&self) -> impl Iterator<Item = (usize, &str, String)> {
        let sizes = |old: &Row, new: &Row| format!(" ({} -> {} bytes)", old.size, new.size);
        let added = self.added.iter().map(|row| (0, &row.path[..], String::new()));
        let removed = self.removed.iter().map(|row| (1, &row.path[..], String::new()));
        added.chain(removed).chain(self.changed.iter().map(move |(old, new)| (2, &old.path[..], sizes(old, new))))
    }

    fn summary(&self) -> String {
        let mut text = format!("{} files added, {} removed, {} changed", self.added.len(), self.removed.len(), self.changed.len());
        if self.unnamed() > 0 {
            let _ = write!(text, "\n{} of the added files have no known name. `names build` with the folder of the new version can find more.", self.unnamed());
        }
        text
    }

    fn json(&self) -> serde_json::Value {
        let rows = |rows: &[Row]| rows.iter().map(|row| json!({ "path": row.path, "size": row.size })).collect::<Vec<_>>();
        let changed: Vec<_> = self.changed.iter().map(|(old, new)| json!({ "path": old.path, "old_size": old.size, "new_size": new.size })).collect();
        json!({ "added": rows(&self.added), "removed": rows(&self.removed), "changed": changed, "unnamed_added": self.unnamed() })
    }

    /// As a Markdown text: the numbers for each archive and type, then every file. `mods` are lines about installed mods.
    fn markdown(&self, names: [&str; 2], mods: &[String]) -> Result<String> {
        const KINDS: [&str; 3] = ["Added", "Removed", "Changed"];
        let archive = |path: &str| path.split('/').next().unwrap_or_default().to_string();
        let ending = |path: &str| path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map_or("none".to_string(), |(_, ending)| ending.to_string());
        let mut out = format!("# From {} to {}\n\n{}\n", names[0], names[1], self.summary());
        for (what, name) in [("Archive", &archive as &dyn Fn(&str) -> String), ("Type", &ending)] {
            let mut numbers: BTreeMap<String, [usize; 3]> = BTreeMap::new();
            self.lines().for_each(|(kind, path, _)| numbers.entry(name(path)).or_default()[kind] += 1);
            write!(out, "\n| {what} | {} |\n| --- | ---: | ---: | ---: |\n", KINDS.join(" | "))?;
            for (name, [added, removed, changed]) in numbers {
                writeln!(out, "| {name} | {added} | {removed} | {changed} |")?;
            }
        }
        let mut heading = None;
        for (kind, path, more) in self.lines() {
            let now = Some((kind, archive(path)));
            if now != heading {
                write!(out, "\n## {} in {}\n\n", KINDS[kind], archive(path))?;
                heading = now;
            }
            writeln!(out, "- `{path}`{more}")?;
        }
        if !mods.is_empty() {
            write!(out, "\n## Installed mods with changed files\n\n")?;
            mods.iter().for_each(|line| out.extend(["- ", line, "\n"]));
        }
        Ok(out)
    }
}

/// Shows what is different between two versions of the game or of an archive, each with a context of its own.
pub fn compare(versions: [(&Ctx, &Path); 2], changelog: Option<&Path>, mods: Option<&Path>) -> Result<()> {
    let [(ctx, old), (_, new)] = versions;
    let [before, after] = versions.map(|(ctx, place)| {
        let mut archives = ctx.all(place)?;
        if place.is_file() {
            // two archives can have different names and still be the same one, so both go by the name of the older
            let (own, name) = (archives[0].label.len(), old.file_name().unwrap_or_default().to_string_lossy());
            archives.iter_mut().for_each(|archive| archive.label = format!("{name}{}", &archive.label[own..]));
        }
        Ok::<_, nyxara_core::error::Error>(rows(ctx, &archives))
    });
    let diff = Diff::new(before?, after?);
    let hit = mods.map_or(Ok(Vec::new()), |folder| mods::affected(ctx, folder, &diff))?;
    if let Some(file) = changelog {
        // the last folder is often called the same
        let name = |path: &Path, parts: usize| {
            let names: Vec<_> = path.components().rev().take(parts).map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
            names.into_iter().rev().collect::<Vec<_>>().join("/")
        };
        let parts = if old.file_name() == new.file_name() { 2 } else { 1 };
        std::fs::write(file, diff.markdown([&name(old, parts), &name(new, parts)], &hit)?).with_context(|| format!("writing {}", file.display()))?;
    }
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if ctx.json {
        writeln!(out, "{}", diff.json())?;
    } else {
        for (kind, path, more) in diff.lines() {
            writeln!(out, "{} {path}{more}", ["+", "-", "~"][kind])?;
        }
        writeln!(out, "{}", diff.summary())?;
    }
    Ok(out.flush()?)
}

#[cfg(test)]
mod tests {
    use nyxara_engine::package::*;

    fn row(path: &str, size: u64, digest: Option<u64>) -> Row {
        Row { path: path.into(), size, stored: size, digest }
    }

    #[test]
    fn versions_are_compared() {
        let old = vec![row("a.rpf/same", 1, Some(1)), row("a.rpf/x.ztd", 2, Some(2)), row("b.rpf/gone", 3, None), row("b.rpf/y", 4, None)];
        let new = vec![row("a.rpf/same", 1, Some(1)), row("a.rpf/x.ztd", 2, Some(3)), row("b.rpf/y", 5, Some(1)), row("b.rpf/0123456789abcdef.awc", 6, None)];
        let diff = Diff::new(old, new);
        let paths = |rows: &[Row]| rows.iter().map(|row| row.path.clone()).collect::<Vec<_>>();
        assert_eq!((paths(&diff.added), paths(&diff.removed)), (vec!["b.rpf/0123456789abcdef.awc".to_string()], vec!["b.rpf/gone".to_string()]));
        assert_eq!(diff.changed.iter().map(|(old, _)| &old.path[..]).collect::<Vec<_>>(), ["a.rpf/x.ztd", "b.rpf/y"]);
        let text = diff.markdown(["1", "2"], &["m: a.rpf/x.ztd".into()]).unwrap();
        for part in ["# From 1 to 2\n\n1 files added, 1 removed, 2 changed\n1 of the added files", "| a.rpf | 0 | 0 | 1 |", "| awc | 1 | 0 | 0 |", "## Changed in b.rpf\n\n- `b.rpf/y` (4 -> 5 bytes)\n", "- m: a.rpf/x.ztd\n"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(Diff::new(vec![row("a", 1, None)], vec![row("a", 1, None)]).summary(), "0 files added, 0 removed, 0 changed");
    }

    #[test]
    fn contents_are_searched() {
        assert!(contains(b"abcABC", b"cA", false) && contains(b"xABCx", b"abc", true) && !contains(b"ABC", b"abc", false) && !contains(b"a", b"ab", true));
    }
}
