//! Keeps an index up to date. An archive is read again only if its size or date is another one, and what is different in
//! it is written down, so that an update of the game can be compared with the version before.

use nyxara_core::context::is_rpf;
use nyxara_core::Ctx;
use nyxara_core::error::{anyhow, Result};
use nyxara_core::explain::explain;
use nyxara_core::rpf::Archive;
use nyxara_index::read::{self, thousands, Labels, Row, Tell, Text};
use nyxara_index::store::{open, set, writing};
use regex::Regex;
use rusqlite::{params, Connection, Transaction};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Plan<'a> {
    /// The folder of the game, by its whole path.
    pub game: &'a Path,
    /// A folder in it that is not the game's own, such as one with mods.
    pub without: Option<&'a Path>,
    /// Only these archives, by path or name. None: all.
    pub only: &'a [String],
    /// Read everything again.
    pub again: bool,
    /// A file with a pattern: archives that it fits come first. It is looked at before each archive, for someone can
    /// open another list meanwhile.
    pub first: Option<&'a Path>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Totals {
    /// Archives and stores that were read now, and all that are in the index.
    pub read: usize,
    pub archives: usize,
    pub files: usize,
    pub named: usize,
    pub texts: usize,
    /// Archives that could not be read, with the reason.
    pub failed: Vec<(String, String)>,
}

/// Size and date of a file.
type Stamp = (u64, i64);

struct Old {
    id: i64,
    stamp: Stamp,
    entries: Option<i64>,
}

fn stamp(file: &Path) -> Option<Stamp> {
    let about = file.metadata().ok()?;
    let date = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((about.len(), date.as_secs() as i64))
}

/// All files of the game by their path in its folder. Links to folders are not followed.
fn stamps(game: &Path, without: Option<&Path>) -> Result<BTreeMap<String, Stamp>> {
    let (mut found, mut folders) = (BTreeMap::new(), vec![game.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        let Ok(files) = std::fs::read_dir(&folder) else { continue };
        for file in files.flatten() {
            let path = file.path();
            if file.file_type().is_ok_and(|sort| sort.is_dir()) {
                if without != Some(&path) {
                    folders.push(path);
                }
            } else if let (Some(stamp), Ok(own)) = (stamp(&path).filter(|_| path.is_file()), path.strip_prefix(game)) {
                found.insert(own.to_string_lossy().replace('\\', "/"), stamp);
            }
        }
    }
    Ok(found)
}

fn has_files(path: &str) -> bool {
    is_rpf(Path::new(path)) || path.to_ascii_lowercase().ends_with(".ttpf")
}

/// Whether another program has the file open to write to it, such as a download.
fn being_written(file: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const OTHERS_MAY_READ: u32 = 1;
        const SHARING_VIOLATION: i32 = 32;
        std::fs::OpenOptions::new().read(true).share_mode(OTHERS_MAY_READ).open(file).is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION))
    }
    #[cfg(not(windows))]
    {
        let _ = file;
        false
    }
}

/// Texts of the archive that is being read. Reading millions of them takes minutes, in which the index itself must not be
/// locked, so they are kept here until all of them are there.
const FRESH: &str = "CREATE TEMP TABLE IF NOT EXISTS fresh(path TEXT, language TEXT, key TEXT, label TEXT, text TEXT)";

/// Reads what is new or different into the index `file`.
pub fn update(ctx: &Ctx, file: &Path, plan: &Plan, tell: Tell) -> Result<Totals> {
    let _alone = writing(file)?;
    let mut base = open(file, &plan.game.to_string_lossy(), plan.again)?;
    base.execute_batch(FRESH)?;
    let now = stamps(plan.game, plan.without)?;
    let names = ctx.names.path.as_deref().and_then(stamp).map_or(String::new(), |(size, date)| format!("{size}:{date}"));
    if nyxara_index::store::about(&base, "names")?.is_some_and(|before| before != names) {
        // More names are known now. The date has every archive read again, also when this is stopped halfway.
        base.execute("UPDATE files SET date=-1 WHERE entries IS NOT NULL", [])?;
    }
    set(&base, "names", &names)?;
    let mut old: HashMap<String, Old> = base.prepare("SELECT id, path, size, date, entries FROM files")?
        .query_map([], |row| Ok((row.get(1)?, Old { id: row.get(0)?, stamp: (row.get::<_, i64>(2)? as u64, row.get(3)?), entries: row.get(4)? })))?
        .collect::<rusqlite::Result<_>>()?;
    let gone: Vec<String> = old.keys().filter(|path| !now.contains_key(*path)).cloned().collect();
    for path in gone {
        let id = old.remove(&path).map(|one| one.id);
        let change = base.transaction()?;
        forget(&change, id.unwrap_or_default())?;
        change.execute("DELETE FROM changes WHERE file=?1", [id])?;
        change.execute("DELETE FROM files WHERE id=?1", [id])?;
        change.commit()?;
    }
    // one that was read before and that another program still writes keeps its reading until it has been let go
    let settling = |path: &str| has_files(path) && old.get(path).is_some_and(|one| one.entries > Some(0)) && being_written(&plan.game.join(path));
    let mut todo: Vec<&String> = now.iter().filter(|(path, stamp)| old.get(*path).is_none_or(|one| one.stamp != **stamp) && !settling(path)).map(|(path, _)| path).collect();
    set(&base, "finished", "0")?;
    let all = todo.len();
    if !plan.only.is_empty() {
        let wanted: HashSet<String> = plan.only.iter().map(|path| path.replace('\\', "/").to_lowercase()).collect();
        todo.retain(|path| wanted.contains(&path.to_lowercase()) || path.rsplit('/').next().is_some_and(|name| wanted.contains(&name.to_lowercase())));
    }
    let left_out = all - todo.len();
    let (whole, mut read) = (todo.iter().map(|path| now[*path].0).sum::<u64>().max(1) as f64, 0u64);
    let (mut totals, labels) = (Totals::default(), OnceLock::new());
    while !todo.is_empty() {
        // what someone looks at comes first, then the small archives, so that every list fills early
        let first = plan.first.and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| Regex::new(text.trim()).ok().filter(|_| !text.trim().is_empty()));
        let next = (0..todo.len()).min_by_key(|&at| (!first.as_ref().is_some_and(|first| first.is_match(todo[at])), now[todo[at]].0)).unwrap_or_default();
        let path = todo.swap_remove(next);
        let stamp = now[path];
        if has_files(path) {
            let (before, mine) = (read as f64 / whole, stamp.0 as f64 / whole);
            tell(before, path);
            let part = |share: f64, text: &str| tell(before + mine * share, text);
            if let Some(problem) = store(ctx, &mut base, plan.game, path, stamp, old.get(path), &labels, &part)? {
                totals.failed.push((path.clone(), problem));
            }
            totals.read += 1;
        } else {
            base.execute("INSERT INTO files(path, size, date, entries) VALUES(?1, ?2, ?3, NULL) ON CONFLICT(path) DO UPDATE SET size=excluded.size, date=excluded.date",
                params![path, stamp.0 as i64, stamp.1])?;
        }
        read += stamp.0;
    }
    if left_out == 0 {
        set(&base, "finished", "1")?;
        set(&base, "made", &SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().to_string())?;
    }
    if all > left_out {
        base.execute_batch("ANALYZE")?;
    }
    // earlier versions left rows of archives behind that had been deleted, which a search still found
    let rows: i64 = base.query_row("SELECT (SELECT count(*) FROM entries) - (SELECT coalesce(sum(entries), 0) FROM files)", [], |row| row.get(0))?;
    if rows != 0 {
        for table in ["entries", "folders", "texts", "changes"] {
            base.execute(&format!("DELETE FROM {table} WHERE file NOT IN (SELECT id FROM files)"), [])?;
        }
    }
    // The log holds what one archive changed until it is folded in, a gigabyte for levels.rpf.
    base.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let count = |question: &str| -> Result<usize> { Ok(base.query_row(question, [], |row| row.get::<_, i64>(0))? as usize) };
    totals.archives = count("SELECT count(*) FROM files WHERE entries IS NOT NULL")?;
    totals.files = count("SELECT coalesce(sum(entries), 0) FROM files")?;
    totals.named = count("SELECT count(*) FROM entries WHERE known=1")?;
    totals.texts = count("SELECT count(*) FROM texts")?;
    Ok(totals)
}

fn forget(change: &Transaction, file: i64) -> Result<()> {
    for table in ["entries", "folders", "texts"] {
        change.execute(&format!("DELETE FROM {table} WHERE file=?1"), [file])?;
    }
    Ok(())
}

/// What an archive has: its rows, and the archives themselves for the texts in them.
fn contents(ctx: &Ctx, file: &Path, path: &str, tell: Tell) -> Result<(Vec<Row>, Vec<Archive>)> {
    // a damaged archive must not end the reading of all others
    catch_unwind(AssertUnwindSafe(|| {
        if !is_rpf(file) {
            return Ok((read::textures(ctx, file, path)?, Vec::new()));
        }
        let archive = Archive { label: path.to_string(), ..Archive::open(&ctx.exe, file)? };
        let archives = read::archives(ctx, archive, tell);
        Ok((read::rows(ctx, &archives), archives))
    })).unwrap_or_else(|_| Err(anyhow!("this archive is damaged in a way that Nyxara does not know")))
}

/// Reads one archive into the index, all of it or nothing. Returns what was wrong with it.
#[allow(clippy::too_many_arguments)]
fn store<'a>(ctx: &'a Ctx, base: &mut Connection, game: &Path, path: &str, stamp: Stamp, old: Option<&Old>, labels: &OnceLock<Labels<'a>>, tell: Tell) -> Result<Option<String>> {
    base.execute("DELETE FROM temp.fresh", [])?;
    // most of the time goes into the rows, unless it is an archive with texts
    let read = contents(ctx, &game.join(path), path, &|share, text| tell(0.6 * share, text));
    let (rows, archives) = match read {
        Ok(read) => read,
        Err(error) => {
            let problem = explain(&error).lines().next().unwrap_or_default().to_string();
            // what was read before is better than nothing. The date has it tried again the next time
            match old.filter(|old| old.entries > Some(0)) {
                Some(old) => base.execute("UPDATE files SET date=-1, note=?1 WHERE id=?2", params![problem, old.id])?,
                None => base.execute("INSERT INTO files(path, size, date, entries, note) VALUES(?1, ?2, -1, 0, ?3) ON CONFLICT(path) DO UPDATE SET \
                                      size=excluded.size, date=excluded.date, note=excluded.note", params![path, stamp.0 as i64, problem])?,
            };
            return Ok(Some(problem));
        }
    };
    if rows.iter().any(may_have_texts) {
        let labels = labels.get_or_init(|| read::labels(ctx));
        let kept = base.transaction()?; // of the temporary table alone
        {
            let mut add = kept.prepare("INSERT INTO temp.fresh VALUES(?1, ?2, ?3, ?4, ?5)")?;
            read::texts(ctx, &archives, labels, &|share, text| tell(0.6 + 0.3 * share, &format!("{path}: {text}")), |texts| {
                for Text { path, key, label, text } in &texts {
                    add.execute(params![path, language(path), format!("{key:08x}"), label, text])?;
                }
                Ok(())
            })?;
        }
        kept.commit()?;
    }
    drop(archives);
    // everything is read: from here on it takes seconds
    let change = base.transaction()?;
    // a date of -1 is no change of the game
    let before = match old.filter(|old| old.entries.is_some() && old.stamp.1 != -1) {
        Some(old) => Some(known(&change, old.id)?),
        None => None,
    };
    change.execute("INSERT INTO files(path, size, date, entries, note) VALUES(?1, ?2, ?3, ?4, '') ON CONFLICT(path) DO UPDATE SET size=excluded.size, \
                    date=excluded.date, entries=excluded.entries, note=excluded.note", params![path, stamp.0 as i64, stamp.1, rows.len() as i64])?;
    let file: i64 = change.query_row("SELECT id FROM files WHERE path=?1", [path], |row| row.get(0))?;
    forget(&change, file)?;
    tell(0.9, &format!("{path}: {} files", thousands(rows.len())));
    {
        let mut folders: HashMap<&str, i64> = HashMap::new();
        let mut add_folder = change.prepare("INSERT INTO folders(file, path) VALUES(?1, ?2)")?;
        let mut add = change.prepare("INSERT INTO entries VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")?;
        for row in &rows {
            let (folder, name) = row.split();
            let folder = match folders.get(folder) {
                Some(id) => *id,
                None => *folders.entry(folder).or_insert(add_folder.insert(params![file, folder])?),
            };
            add.execute(params![file, folder, name, row.ending, row.size as i64, row.stored as i64, row.at as i64, format!("{:016x}", row.hash), row.known, row.digest])?;
        }
    }
    if let Some(before) = before {
        change.execute("DELETE FROM changes WHERE file=?1", [file])?;
        let mut add = change.prepare("INSERT INTO changes VALUES(?1, ?2, ?3, ?4, ?5, ?6)")?;
        for (what, path, ending, old, new) in compare(&before, &rows) {
            add.execute(params![file, what, path, ending, old.map(|size| size as i64), new.map(|size| size as i64)])?;
        }
    }
    change.execute("INSERT INTO texts SELECT ?1, path, language, key, label, text FROM temp.fresh ORDER BY rowid", [file])?;
    change.execute("DELETE FROM temp.fresh", [])?;
    change.commit()?;
    Ok(None)
}

fn may_have_texts(row: &Row) -> bool {
    row.ending.ends_with("ldbmt") || row.ending.is_empty() && row.path.to_ascii_lowercase().contains("/lang/")
}

/// The language of a text by where it is: `data/lang/american_final.rpf/global` is in `american_final`. The window makes
/// a name of that.
fn language(path: &str) -> &str {
    let low = path.to_ascii_lowercase();
    let folder = low.find("lang/").and_then(|at| path[at + 5..].split('/').next().filter(|name| at + 5 + name.len() < path.len()));
    match folder.map(|name| if name.to_ascii_lowercase().ends_with(".rpf") { &name[..name.len() - 4] } else { name }) {
        None | Some("") => "Other",
        Some(name) => name,
    }
}

/// What a file was at the last reading.
struct Was {
    path: String,
    ending: String,
    size: u64,
    digest: String,
    hash: String,
}

fn known(base: &Connection, file: i64) -> Result<Vec<Was>> {
    let mut question = base.prepare("SELECT f.path, e.name, e.type, e.size, e.digest, e.hash FROM entries e JOIN folders f ON f.id=e.folder WHERE e.file=?1")?;
    let rows = question.query_map([file], |row| {
        let (folder, name): (String, String) = (row.get(0)?, row.get(1)?);
        Ok(Was { path: format!("{folder}/{name}"), ending: row.get(2)?, size: row.get::<_, i64>(3)? as u64, digest: row.get(4)?, hash: row.get(5)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

type Change<'a> = (&'static str, &'a str, &'a str, Option<u64>, Option<u64>);

/// What is different. Names may be known now that were not then: such a file is still the same one.
fn compare<'a>(before: &'a [Was], now: &'a [Row]) -> Vec<Change<'a>> {
    let hashes: HashSet<String> = now.iter().map(|row| format!("{:016x}", row.hash)).collect();
    let old_hashes: HashSet<&str> = before.iter().map(|was| &was.hash[..]).collect();
    let rows: HashMap<&str, &Row> = now.iter().map(|row| (&row.path[..], row)).collect();
    let paths: HashSet<&str> = before.iter().map(|was| &was.path[..]).collect();
    let mut found: Vec<Change> = before.iter().filter_map(|was| match rows.get(&was.path[..]) {
        None => (!hashes.contains(&was.hash)).then_some(("Removed", &was.path[..], &was.ending[..], Some(was.size), None)),
        Some(row) => {
            let other = row.size != was.size || !was.digest.is_empty() && !row.digest.is_empty() && was.digest != row.digest;
            other.then_some(("Changed", &was.path[..], &was.ending[..], Some(was.size), Some(row.size)))
        }
    }).collect();
    found.extend(now.iter().filter(|row| !paths.contains(&row.path[..]) && !old_hashes.contains(&format!("{:016x}", row.hash)[..]))
        .map(|row| ("Added", &row.path[..], &row.ending[..], None, Some(row.size))));
    found
}

#[cfg(test)]
mod tests;
