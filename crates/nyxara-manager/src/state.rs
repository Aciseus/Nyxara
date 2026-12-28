//! What Nyxara remembers in a database: installed mods, how the clean game looked, and the journal of what it put where.
//!
//! The journal is written ahead: an entry is stored as `pending` before a file is touched, so what was interrupted by a crash or a
//! power cut can always be undone.

use indexmap::IndexMap;
use nyxara_core::error::Result;
use nyxara_manager::records::Mod;
use nyxara_manager::util;
use parking_lot::ReentrantMutex;
use rusqlite::{params, Connection, OptionalExtension, Params, Row};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS mods(id TEXT PRIMARY KEY, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS baseline(rel TEXT PRIMARY KEY, sha TEXT, size INTEGER);
CREATE TABLE IF NOT EXISTS journal(
    seq INTEGER PRIMARY KEY AUTOINCREMENT, deploy_id TEXT, rel TEXT, mod_id TEXT,
    sha TEXT, backup TEXT, status TEXT, hash_algorithm TEXT NOT NULL DEFAULT 'sha256');
CREATE TABLE IF NOT EXISTS deployments(
    id TEXT PRIMARY KEY, ts TEXT, profile TEXT, build_hash TEXT, status TEXT);
CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY, v TEXT);
CREATE TABLE IF NOT EXISTS file_fingerprints(
    path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
    algorithm TEXT NOT NULL, digest TEXT NOT NULL);";

/// One file that Nyxara put somewhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub seq: i64,
    pub rel: String,
    pub mod_id: String,
    pub sha: String,
    pub backup: Option<String>,
    pub status: String,
    pub hash_algorithm: String,
}

/// A file of the clean game.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub rel: String,
    pub sha: Option<String>,
    pub size: u64,
}

pub struct State(ReentrantMutex<Connection>);

/// Whether something failed because the file that lists the mods cannot be read as one.
pub fn is_damaged(error: &nyxara_core::error::Error) -> bool {
    error.chain().any(|one| one.is::<rusqlite::Error>())
}

impl State {
    pub fn open(path: &Path) -> Result<Self> {
        let base = Connection::open(path)?;
        base.busy_timeout(Duration::from_secs(30))?;
        base.pragma_update(None, "journal_mode", "WAL")?;
        base.pragma_update(None, "synchronous", "FULL")?;
        base.execute_batch(TABLES)?;
        let known: bool = base.query_row("SELECT count(*) FROM pragma_table_info('journal') WHERE name='hash_algorithm'", [], |row| row.get(0))?;
        if !known {
            base.execute_batch("ALTER TABLE journal ADD COLUMN hash_algorithm TEXT NOT NULL DEFAULT 'sha256'")?;
        }
        Ok(Self(ReentrantMutex::new(base)))
    }

    fn rows<T>(&self, question: &str, values: impl Params, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let base = self.0.lock();
        let mut asked = base.prepare_cached(question)?;
        let rows = asked.query_map(values, read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    fn change(&self, order: &str, values: impl Params) -> Result<()> {
        self.0.lock().prepare_cached(order)?.execute(values)?;
        Ok(())
    }

    // ------------------------------------------------------------ mods
    pub fn save_mod(&self, record: &Mod) -> Result<()> {
        self.change("INSERT INTO mods(id,json) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
                    params![record.id, serde_json::to_string(record)?])
    }

    pub fn get_mod(&self, id: &str) -> Result<Option<Mod>> {
        let text: Option<String> = self.0.lock().query_row("SELECT json FROM mods WHERE id=?", [id], |row| row.get(0)).optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn all_mods(&self) -> Result<IndexMap<String, Mod>> {
        let rows = self.rows("SELECT id,json FROM mods ORDER BY id", [], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        Ok(rows.into_iter().filter_map(|(id, text)| Some((id, serde_json::from_str(&text).ok()?))).collect())
    }

    pub fn delete_mod(&self, id: &str) -> Result<()> {
        self.change("DELETE FROM mods WHERE id=?", [id])
    }

    // ------------------------------------------------------------ the clean game
    pub fn set_baseline(&self, rows: &[Known]) -> Result<()> {
        let base = self.0.lock();
        let task = base.unchecked_transaction()?;
        task.execute("DELETE FROM baseline", [])?;
        {
            let mut add = task.prepare("INSERT INTO baseline(rel,sha,size) VALUES(?,?,?)")?;
            for one in rows {
                add.execute(params![one.rel, one.sha, one.size as i64])?;
            }
        }
        Ok(task.commit()?)
    }

    pub fn baseline(&self) -> Result<Vec<Known>> {
        self.rows("SELECT rel,sha,size FROM baseline", [], |row| Ok(Known { rel: row.get(0)?, sha: row.get(1)?, size: row.get::<_, i64>(2)? as u64 }))
    }

    // ------------------------------------------------------------ the journal
    pub fn journal_add(&self, deploy: &str, rel: &str, mod_id: &str, sha: &str, backup: Option<&str>, algorithm: &str) -> Result<i64> {
        let base = self.0.lock();
        base.execute("INSERT INTO journal(deploy_id,rel,mod_id,sha,backup,status,hash_algorithm) VALUES(?,?,?,?,?,'pending',?)",
                     params![deploy, rel, mod_id, sha, backup, algorithm])?;
        Ok(base.last_insert_rowid())
    }

    pub fn journal_mark(&self, seq: i64, status: &str) -> Result<()> {
        self.change("UPDATE journal SET status=? WHERE seq=?", params![status, seq])
    }

    pub fn journal_owner(&self, seq: i64, mod_id: &str) -> Result<()> {
        self.change("UPDATE journal SET mod_id=? WHERE seq=?", params![mod_id, seq])
    }

    pub fn journal(&self) -> Result<Vec<Entry>> {
        self.rows("SELECT seq,rel,mod_id,sha,backup,status,hash_algorithm FROM journal ORDER BY seq", [], |row| Ok(Entry {
            seq: row.get(0)?, rel: row.get(1)?, mod_id: row.get(2)?, sha: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            backup: row.get::<_, Option<String>>(4)?.filter(|name| !name.is_empty()), status: row.get(5)?, hash_algorithm: row.get(6)?,
        }))
    }

    pub fn journal_remove(&self, seq: i64) -> Result<()> {
        self.change("DELETE FROM journal WHERE seq=?", [seq])
    }

    // ------------------------------------------------------------ deployments
    pub fn deployment_start(&self, id: &str, profile: &str, build: &str) -> Result<()> {
        self.change("INSERT INTO deployments VALUES(?,?,?,?,'running')", params![id, util::now("%Y-%m-%d %H:%M:%S"), profile, build])
    }

    pub fn deployment_finish(&self, id: &str, status: &str) -> Result<()> {
        self.change("UPDATE deployments SET status=? WHERE id=?", params![status, id])
    }

    /// How the last deployment ended: `running`, `committed` or `failed`.
    pub fn last_deployment(&self) -> Result<Option<String>> {
        Ok(self.0.lock().query_row("SELECT status FROM deployments ORDER BY ts DESC, rowid DESC LIMIT 1", [], |row| row.get(0)).optional()?)
    }

    // ------------------------------------------------------------ notes
    pub fn note<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let text: Option<String> = self.0.lock().query_row("SELECT v FROM kv WHERE k=?", [key], |row| row.get(0)).optional().ok()?;
        serde_json::from_str(&text?).ok()
    }

    pub fn set_note(&self, key: &str, value: &impl Serialize) -> Result<()> {
        self.change("INSERT INTO kv VALUES(?,?) ON CONFLICT(k) DO UPDATE SET v=excluded.v", params![key, serde_json::to_string(value)?])
    }

    pub fn note_value(&self, key: &str) -> Value {
        self.note(key).unwrap_or(Value::Null)
    }

    // ------------------------------------------------------------ fingerprints of large files
    pub fn fingerprint(&self, path: &Path, size: u64, changed: i64, algorithm: &str) -> Result<Option<String>> {
        Ok(self.0.lock().query_row("SELECT digest FROM file_fingerprints WHERE path=? AND size=? AND mtime_ns=? AND algorithm=?",
                                   params![util::resolve(path).to_string_lossy(), size as i64, changed, algorithm], |row| row.get(0)).optional()?)
    }

    pub fn set_fingerprint(&self, path: &Path, size: u64, changed: i64, algorithm: &str, digest: &str) -> Result<()> {
        self.change("INSERT INTO file_fingerprints(path,size,mtime_ns,algorithm,digest) VALUES(?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET \
                     size=excluded.size,mtime_ns=excluded.mtime_ns,algorithm=excluded.algorithm,digest=excluded.digest",
                    params![util::resolve(path).to_string_lossy(), size as i64, changed, algorithm, digest])
    }
}
