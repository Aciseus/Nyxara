//! The database of an index: one file, SQLite, which the window reads too (`app/gamefiles.py`).

use nyxara_core::error::{bail, Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Another number has everything read again.
pub const FORMAT: &str = "1";

/// `files` are those in the folder of the game, `entries` the ones in archives. A date of -1 means: read it again.
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS about(key TEXT PRIMARY KEY, value TEXT);
    CREATE TABLE IF NOT EXISTS files(id INTEGER PRIMARY KEY, path TEXT UNIQUE, size INTEGER, date INTEGER, entries INTEGER, note TEXT);
    CREATE TABLE IF NOT EXISTS folders(id INTEGER PRIMARY KEY, file INTEGER, path TEXT UNIQUE);
    CREATE TABLE IF NOT EXISTS entries(file INTEGER, folder INTEGER, name TEXT, type TEXT, size INTEGER, stored INTEGER, offset INTEGER,
                                       hash TEXT, known INTEGER, digest TEXT);
    CREATE TABLE IF NOT EXISTS texts(file INTEGER, path TEXT, language TEXT, key TEXT, label TEXT, text TEXT);
    CREATE TABLE IF NOT EXISTS changes(file INTEGER, change TEXT, path TEXT, type TEXT, before INTEGER, after INTEGER);
    CREATE INDEX IF NOT EXISTS by_type ON entries(type);
    CREATE INDEX IF NOT EXISTS by_folder ON entries(folder);
    CREATE INDEX IF NOT EXISTS by_file ON entries(file);
    CREATE INDEX IF NOT EXISTS by_language ON texts(language);
";

/// How long to wait for another program that is writing.
const PATIENCE: Duration = Duration::from_secs(30);

/// Opens an index that is there, to look something up.
pub fn look(file: &Path) -> Result<Connection> {
    let base = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("there is no index at {}. `index` makes one", file.display()))?;
    base.busy_timeout(PATIENCE)?;
    base.pragma_update(None, "query_only", true)?;
    base.pragma_update(None, "mmap_size", 4i64 << 30)?;
    Ok(base)
}

/// Held while an index is changed. The system lets go of it with the program that holds it, however that ends.
pub struct Writing(#[allow(dead_code)] std::fs::File);

/// The right to change an index. Two readings of the same game would wait for each other until one gives up with
/// "database is locked", so the second one is told at once.
pub fn writing(file: &Path) -> Result<Writing> {
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    let mut path = file.as_os_str().to_owned();
    path.push(".lock");
    let own = std::fs::File::options().read(true).write(true).create(true).truncate(false).open(&path).with_context(|| format!("opening {}", Path::new(&path).display()))?;
    match own.try_lock() {
        Ok(()) => Ok(Writing(own)),
        Err(std::fs::TryLockError::WouldBlock) => bail!("{BUSY}"),
        Err(std::fs::TryLockError::Error(error)) if error.kind() == std::io::ErrorKind::Unsupported => Ok(Writing(own)), // a drive without locks
        Err(std::fs::TryLockError::Error(error)) => Err(error).with_context(|| format!("locking {}", Path::new(&path).display())),
    }
}

/// What the second reading is told.
pub const BUSY: &str = "the game is already being read. That goes on, and the lists fill as it does";

/// Opens the index of `game` to change it. One of another game or format, a damaged one, or any with `again` starts anew.
pub fn open(file: &Path, game: &str, again: bool) -> Result<Connection> {
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    let kept = file.is_file() && !again && connect(file).and_then(|base| belongs(&base, game)).unwrap_or(false);
    // a window can have the old one open for longer. Then it is emptied, which takes more time than deleting it
    let removed = kept || remove(file).is_ok();
    let base = connect(file)?;
    if !removed {
        base.execute_batch("DROP TABLE IF EXISTS about; DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS folders; DROP TABLE IF EXISTS entries; DROP TABLE IF EXISTS texts; DROP TABLE IF EXISTS changes;")?;
    }
    base.execute_batch(TABLES)?;
    set(&base, "game", game)?;
    set(&base, "format", FORMAT)?;
    Ok(base)
}

fn connect(file: &Path) -> Result<Connection> {
    let base = Connection::open(file).with_context(|| format!("opening the index {}", file.display()))?;
    base.busy_timeout(PATIENCE)?;
    base.pragma_update(None, "journal_mode", "WAL")?;
    base.pragma_update(None, "synchronous", "NORMAL")?;
    base.pragma_update(None, "journal_size_limit", 64i64 << 20)?; // the log is cut back to this, not kept at its largest
    base.pragma_update(None, "cache_size", -(512i64 << 10))?; // in KB
    Ok(base)
}

fn belongs(base: &Connection, game: &str) -> Result<bool> {
    let tables: i64 = base.query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('about', 'files', 'folders', 'entries', 'texts', 'changes')", [], |row| row.get(0))?;
    Ok(tables == 0 || tables == 6 && about(base, "game")?.is_none_or(|one| one == game) && about(base, "format")?.is_none_or(|one| one == FORMAT))
}

/// Deletes an index. A window can be reading it at this moment, which mostly ends soon.
fn remove(file: &Path) -> Result<()> {
    for ending in ["", "-wal", "-shm"] {
        let mut path = file.as_os_str().to_owned();
        path.push(ending);
        let path = PathBuf::from(path);
        let mut tries = 0;
        while let Err(error) = std::fs::remove_file(&path) {
            if error.kind() == std::io::ErrorKind::NotFound {
                break;
            }
            tries += 1;
            if tries > 5 {
                return Err(error).with_context(|| format!("deleting the old index {}", path.display()));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

pub fn about(base: &Connection, key: &str) -> Result<Option<String>> {
    Ok(base.query_row("SELECT value FROM about WHERE key=?1", [key], |row| row.get(0)).optional()?)
}

pub fn set(base: &Connection, key: &str, value: &str) -> Result<()> {
    base.execute("INSERT OR REPLACE INTO about VALUES(?1, ?2)", [key, value])?;
    Ok(())
}
