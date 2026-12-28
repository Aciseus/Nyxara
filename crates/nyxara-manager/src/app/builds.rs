//! Comparing builds of the game: what it was is kept under a name, and compared with what it is later.

use nyxara_core::error::{bail, Result};
use nyxara_manager::app::App;
use nyxara_manager::archives::free;
use nyxara_manager::disk;
use nyxara_manager::util::{human_size, natural};
use rusqlite::{params, Connection, OpenFlags, Row};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TABLES: &str = "CREATE TABLE about(key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE files(path TEXT PRIMARY KEY, type TEXT, size INTEGER, digest TEXT) WITHOUT ROWID;
CREATE TABLE texts(key TEXT PRIMARY KEY, label TEXT, text TEXT) WITHOUT ROWID;
CREATE TABLE natives(program TEXT, native TEXT, calls INTEGER, PRIMARY KEY(program, native)) WITHOUT ROWID;";
const FILES: [(&str, &str); 3] = [
    ("added", "SELECT n.path, n.type, NULL, n.size FROM b.files n LEFT JOIN files o ON o.path=n.path WHERE o.path IS NULL"),
    ("removed", "SELECT o.path, o.type, o.size, NULL FROM files o LEFT JOIN b.files n ON n.path=o.path WHERE n.path IS NULL"),
    ("changed", "SELECT n.path, n.type, o.size, n.size FROM files o JOIN b.files n ON n.path=o.path WHERE o.size<>n.size OR (o.digest<>'' AND n.digest<>'' AND o.digest<>n.digest)"),
];
const TEXTS: [(&str, &str); 3] = [
    ("added", "SELECT n.key, n.label, NULL, n.text FROM b.texts n LEFT JOIN texts o ON o.key=n.key WHERE o.key IS NULL"),
    ("removed", "SELECT o.key, o.label, o.text, NULL FROM texts o LEFT JOIN b.texts n ON n.key=o.key WHERE n.key IS NULL"),
    ("changed", "SELECT n.key, n.label, o.text, n.text FROM texts o JOIN b.texts n ON n.key=o.key WHERE o.text<>n.text"),
];
const GONE: &str = "That build is not kept any more.";
const NOT_READ: &str = "Read the game first: open the RPF Manager and let it finish.";

fn is_name(name: &str) -> bool {
    pattern!(r"^[\w .()+-]{1,60}$").is_match(name)
}

fn open(file: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?)
}

fn all<T>(base: &Connection, question: &str, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    Ok(base.prepare(question)?.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
}

fn about(base: &Connection, table: &str) -> Result<HashMap<String, String>> {
    Ok(all(base, &format!("SELECT key, value FROM {table}"), |row| Ok((row.get(0)?, row.get(1)?)))?.into_iter().collect())
}

/// A row as it is, whatever is in it.
fn cells(row: &Row, count: usize) -> rusqlite::Result<Value> {
    (0..count).map(|at| Ok(match row.get(at)? {
        rusqlite::types::Value::Null | rusqlite::types::Value::Blob(_) => Value::Null,
        rusqlite::types::Value::Integer(number) => json!(number),
        rusqlite::types::Value::Real(number) => json!(number),
        rusqlite::types::Value::Text(text) => json!(text),
    })).collect()
}

/// What two kept builds differ in.
fn compare(first: &Path, second: &Path) -> Result<Map<String, Value>> {
    let base = open(first)?;
    base.execute("ATTACH DATABASE ? AS b", [second.to_string_lossy()])?;
    let count = |question: &str| -> Result<Value> { Ok(json!(base.query_row(&format!("SELECT count(*) FROM ({question})"), [], |row| row.get::<_, i64>(0))?)) };
    let (mut out, mut scripts) = (Map::new(), Map::new());
    for (key, question) in FILES {
        out.insert(key.into(), count(question)?);
        out.insert(format!("{key}_types"), all(&base, &format!("SELECT type, count(*) FROM ({question}) GROUP BY type ORDER BY 2 DESC LIMIT 40"), |row| cells(row, 2))?.into());
        out.insert(format!("{key}_rows"), all(&base, &format!("{question} ORDER BY 1 LIMIT 3000"), |row| cells(row, 4))?.into());
        scripts.insert(key.into(), all(&base, &format!("SELECT path FROM ({question}) WHERE type='zscript' ORDER BY 1 LIMIT 3000"), |row| cells(row, 1))?.into());
    }
    out.insert("scripts".into(), scripts.into());
    let mut names: HashMap<String, String> = HashMap::new();
    for table in ["about", "b.about"] { names.extend(about(&base, table)?.get("names").and_then(|names| serde_json::from_str::<HashMap<String, String>>(names).ok()).unwrap_or_default()); }
    let used = |table: &str| -> Result<HashMap<String, i64>> { Ok(all(&base, &format!("SELECT native, sum(calls) FROM {table} GROUP BY native"), |row| Ok((row.get(0)?, row.get(1)?)))?.into_iter().collect()) };
    let (before, after) = (used("natives")?, used("b.natives")?);
    for (key, those, others) in [("natives_new", &after, &before), ("natives_gone", &before, &after)] {
        let mut rows: Vec<(&String, &str, i64)> = those.iter().filter(|(native, _)| !others.contains_key(*native)).map(|(native, calls)| (native, names.get(native).map_or("", String::as_str), *calls)).collect();
        rows.sort_by_cached_key(|(native, name, _)| natural(if name.is_empty() { native } else { name }));
        out.insert(key.into(), json!(rows.iter().take(3000).collect::<Vec<_>>()));
    }
    for (key, question) in TEXTS {
        out.insert(format!("texts_{key}"), count(question)?);
        out.insert(format!("texts_{key}_rows"), all(&base, &format!("{question} LIMIT 2000"), |row| cells(row, 4))?.into());
    }
    Ok(out)
}

impl App {
    fn builds(&self) -> Result<PathBuf> {
        let home = self.manager.paths.root.join("builds");
        disk::make_dir(&home)?;
        Ok(home)
    }

    fn build(&self, name: &str) -> Result<PathBuf> {
        let file = self.builds()?.join(format!("{name}.db"));
        if !is_name(name) || !file.is_file() {
            bail!(GONE);
        }
        Ok(file)
    }

    /// The builds kept for comparing: name, version of the game, when, files, size.
    pub fn tool_builds(self: &Arc<Self>) -> Result<Value> {
        let mut files: Vec<PathBuf> = disk::list(self.builds()?)?.into_iter().filter(|file| disk::ending(file) == ".db").collect();
        files.sort_by_cached_key(|file| std::cmp::Reverse(disk::about(file).map_or(0, |about| disk::changed(&about))));
        Ok(files.iter().filter_map(|file| {
            let about = about(&open(file).ok()?, "about").ok()?;
            let text = |key: &str| about.get(key).cloned().unwrap_or_default();
            Some(json!([disk::stem(file), text("version"), text("made"), text("files").parse::<u64>().unwrap_or(0), human_size(disk::size(file).unwrap_or(0) as f64)]))
        }).collect())
    }

    /// What the game is now: its files, its English text and the natives its scripts call.
    fn write_build(&self, target: &Path) -> Result<u64> {
        if !self.manager.index_ready() {
            bail!(NOT_READ);
        }
        let (natives, languages) = (self.native_index()?, self.manager.spoken("English")?);
        let mut base = Connection::open(target)?;
        base.execute_batch(&format!("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; {TABLES}"))?;
        base.execute("ATTACH DATABASE ? AS game", [self.manager.files.file.to_string_lossy()])?;
        let work = base.transaction()?;
        work.execute("INSERT OR IGNORE INTO files SELECT f.path || '/' || e.name, e.type, e.size, coalesce(e.digest, '') FROM game.entries e JOIN game.folders f ON f.id=e.folder", [])?;
        for language in languages {
            work.execute("INSERT OR IGNORE INTO texts SELECT hash, label, text FROM game.texts WHERE language=?", [language])?;
        }
        {
            let mut add = work.prepare("INSERT OR IGNORE INTO natives VALUES (?,?,?)")?;
            for (program, used) in &natives.programs { for (native, calls) in used { add.execute(params![program, native, *calls as i64])?; } }
        }
        let files: u64 = work.query_row("SELECT count(*) FROM files", [], |row| row.get(0))?;
        for (key, value) in [("version", self.manager.game_version()), ("made", nyxara_manager::util::now("%Y-%m-%d %H:%M")), ("files", files.to_string()), ("names", serde_json::to_string(&natives.names)?)] {
            work.execute("INSERT INTO about VALUES (?,?)", [key, &value])?;
        }
        work.commit()?;
        base.execute("DETACH DATABASE game", [])?;
        Ok(files)
    }

    /// Keep what the game is now under a name.
    pub fn tool_build_save(self: &Arc<Self>, name: String) -> Result<Value> {
        let name = name.trim();
        if !is_name(name) {
            bail!("Give the build a short name of letters, numbers and spaces.");
        }
        let target = self.builds()?.join(format!("{name}.db"));
        if target.exists() {
            bail!("A build with that name is kept already.");
        }
        let part = free(target.with_extension("part"));
        let made = self.write_build(&part).and_then(|files| disk::rename(&part, &target).map(|_| files));
        let _ = disk::remove(&part);
        self.manager.log(&format!("Kept the build '{name}' for comparing ({} files).", nyxara_manager::util::thousands(made? as i64)));
        self.tool_builds()
    }

    pub fn tool_build_drop(self: &Arc<Self>, name: String) -> Result<Value> {
        if let Ok(file) = self.build(&name) { disk::remove(file)?; }
        self.tool_builds()
    }

    /// What changed from the build `old` to `new`, or to the game as it is now: files added, removed and changed, scripts, the natives
    /// they call, and English text.
    pub fn tool_build_compare(self: &Arc<Self>, old: String, new: Option<String>) -> Result<Value> {
        let (first, new, holder) = (self.build(&old)?, new.unwrap_or_default(), disk::Box::new(&self.manager.paths.tmp(), "tmp")?);
        let second = if new.is_empty() {                 // the game now: kept for this comparison only
            let now = holder.join("now.db");
            self.write_build(&now)?;
            now
        } else {
            self.build(&new)?
        };
        let mut out = compare(&first, &second)?;
        out.insert("old".into(), old.into());
        out.insert("new".into(), if new.is_empty() { "The game now".into() } else { new.into() });
        Ok(out.into())
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::app::builds::*;

    #[test]
    fn two_builds_are_compared() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-builds").unwrap();
        let make = |name: &str, rows: &str| {
            let file = holder.join(name);
            Connection::open(&file).unwrap().execute_batch(&format!("{TABLES} {rows}")).unwrap();
            file
        };
        let old = make("old.db", "INSERT INTO files VALUES ('a','zdr',1,'x'),('b','zscript',2,''),('c','zdr',3,'y'); INSERT INTO texts VALUES ('1','l','Hello'),('2','m','Gone'); INSERT INTO natives VALUES ('p','aa',2);");
        let new = make("new.db", "INSERT INTO files VALUES ('a','zdr',1,'z'),('c','zdr',3,'y'),('d','zscript',4,''); INSERT INTO texts VALUES ('1','l','Hi'),('3','n','New'); INSERT INTO natives VALUES ('p','bb',5); INSERT INTO about VALUES ('names','{\"bb\":\"WAIT\"}');");
        let out = Value::Object(compare(&old, &new).unwrap());
        assert_eq!([&out["added"], &out["removed"], &out["changed"]], [1, 1, 1]);
        assert_eq!((&out["changed_rows"], &out["scripts"]), (&json!([["a", "zdr", 1, 1]]), &json!({"added": [["d"]], "removed": [["b"]], "changed": []})));
        assert_eq!((&out["natives_new"], &out["natives_gone"]), (&json!([["bb", "WAIT", 5]]), &json!([["aa", "", 2]])));
        assert_eq!((&out["texts_changed_rows"], &out["texts_added"]), (&json!([["1", "l", "Hello", "Hi"]]), &json!(1)));
        assert!(is_name("1.0.2 (Dec)") && !is_name("../x") && !is_name(""));
    }
}
