//! What is in an archive and in the archives in it, or in a texture store: a row for each file, and the texts.

use nyxara_core::Ctx;
use nyxara_core::error::Result;
use nyxara_core::hash::joaat;
use nyxara_core::rpf::{Archive, Entry};
use nyxara_formats::{texttable, ttpf::Store};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A file in an archive, or a texture in a store.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The archive's path and the file's own.
    pub path: String,
    /// The ending of its type, if it has one.
    pub ending: String,
    pub size: u64,
    pub stored: u64,
    pub at: u64,
    pub hash: u64,
    /// Whether `path` has its name, not its hash.
    pub known: bool,
    /// A sum over its contents, or how large a texture is.
    pub digest: String,
}

impl Row {
    pub fn of(ctx: &Ctx, archive: &Archive, entry: &Entry) -> Row {
        Row {
            path: format!("{}/{}", archive.label, ctx.name(entry)),
            ending: if archive.is_archive(entry) { "rpf" } else { ctx.ending(entry).unwrap_or_default() }.to_string(),
            size: entry.size,
            stored: entry.stored,
            at: entry.at,
            hash: entry.name,
            known: ctx.names.get(entry.name).is_some(),
            digest: entry.digest.map(|digest| format!("{digest:016x}")).unwrap_or_default(),
        }
    }

    /// The folder or archive it is in, and its name there.
    pub fn split(&self) -> (&str, &str) {
        self.path.rsplit_once('/').unwrap_or(("", &self.path))
    }
}

/// Hears how far something is: a share of 1, and what it is at.
pub type Tell<'a> = &'a (dyn Fn(f64, &str) + Sync);

/// Lets a word through every tenth of a second at most.
struct Now<'a> {
    tell: Tell<'a>,
    last: Mutex<Option<Instant>>,
}

impl Now<'_> {
    fn say(&self, share: impl FnOnce() -> f64, text: impl FnOnce() -> String) {
        let Ok(mut last) = self.last.try_lock() else { return };
        if last.is_none_or(|last| last.elapsed() >= Duration::from_millis(100)) {
            *last = Some(Instant::now());
            (self.tell)(share(), &text());
        }
    }
}

pub fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|part| std::str::from_utf8(part).unwrap_or_default()).collect();
    parts.join(",")
}

/// `archive` and all archives in it. Those that do not open are named and left out.
pub fn archives(ctx: &Ctx, archive: Archive, tell: Tell) -> Vec<Archive> {
    let all = archive.entries.iter().filter(|entry| archive.is_archive(entry)).count().max(1);
    let (done, files, now) = (AtomicUsize::new(0), AtomicUsize::new(archive.entries.len()), Now { tell, last: Mutex::new(None) });
    fn below(ctx: &Ctx, archive: Archive, seen: &(dyn Fn(&Archive) + Sync), after: &(dyn Fn() + Sync)) -> Vec<Archive> {
        let inner: Vec<Vec<Archive>> = archive.entries.par_iter().filter(|entry| archive.is_archive(entry)).map(|entry| {
            let name = ctx.name(entry);
            let found = match archive.nested(&ctx.exe, entry, &name) {
                Ok(inner) => {
                    seen(&inner);
                    below(ctx, inner, seen, &|| ())
                }
                Err(error) => {
                    eprintln!("{}/{name}: {error:#}", archive.label);
                    Vec::new()
                }
            };
            after();
            found
        }).collect();
        std::iter::once(archive).chain(inner.into_iter().flatten()).collect()
    }
    let seen = |inner: &Archive| {
        let count = files.fetch_add(inner.entries.len(), Ordering::Relaxed) + inner.entries.len();
        now.say(|| done.load(Ordering::Relaxed) as f64 / all as f64, || format!("{}: {} files", inner.label, thousands(count)));
    };
    below(ctx, archive, &seen, &|| { done.fetch_add(1, Ordering::Relaxed); })
}

pub fn rows(ctx: &Ctx, archives: &[Archive]) -> Vec<Row> {
    archives.par_iter().flat_map_iter(|archive| archive.entries.iter().map(move |entry| Row::of(ctx, archive, entry))).collect()
}

/// The textures of a store, whose paths start with `label`.
pub fn textures(ctx: &Ctx, file: &Path, label: &str) -> Result<Vec<Row>> {
    let store = Store::open(file)?;
    Ok(store.textures.iter().map(|texture| {
        let (at, stored) = store.place(texture).unwrap_or_default();
        let known = ctx.names.get(texture.hash);
        Row {
            path: format!("{label}/{}", known.map_or_else(|| format!("{:016x}", texture.hash), str::to_string)),
            ending: "texture".into(),
            size: stored,
            stored,
            at,
            hash: texture.hash,
            known: known.is_some(),
            digest: format!("{}x{}", texture.width, texture.height),
        }
    }).collect())
}

/// A line that the game says or shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub path: String,
    pub key: u32,
    /// Empty if it is not known.
    pub label: String,
    pub text: String,
}

/// The labels of texts by their hashes, from the list of names.
pub type Labels<'a> = HashMap<u32, &'a str>;

pub fn labels(ctx: &Ctx) -> Labels<'_> {
    ctx.names.all().map(|name| (joaat(name), name)).collect()
}

/// Reads all texts in these archives and gives them to `take`, some thousand at a time.
pub fn texts(ctx: &Ctx, archives: &[Archive], labels: &Labels, tell: Tell, mut take: impl FnMut(Vec<Text>) -> Result<()>) -> Result<()> {
    const LARGEST: u64 = 64 << 20;
    const AT_ONCE: usize = 256;
    // text tables have a type of their own; a file without a type can be one too
    let possible = |entry: &&Entry| entry.size < LARGEST && ctx.ending(entry).is_none_or(|ending| ending.ends_with("ldbmt"));
    let files: Vec<_> = archives.iter().flat_map(|archive| archive.entries.iter().filter(possible).map(move |entry| (archive, entry))).collect();
    let (send, receive) = std::sync::mpsc::sync_channel(4);
    std::thread::scope(|scope| {
        let files = &files;
        scope.spawn(move || {
            for part in files.chunks(AT_ONCE) {
                let read: Vec<Vec<Text>> = part.par_iter().map(|(archive, entry)| {
                    let Ok(Some(rows)) = archive.read(&ctx.exe, entry).and_then(|contents| texttable::entries(&contents)) else { return Vec::new() };
                    let path = format!("{}/{}", archive.label, ctx.name(entry));
                    rows.into_iter().map(|(key, text)| Text { path: path.clone(), key, label: labels.get(&key).unwrap_or(&"").to_string(), text }).collect()
                }).collect();
                if send.send(read).is_err() {
                    return; // nobody wants more
                }
            }
        });
        let now = Now { tell, last: Mutex::new(None) };
        for (number, read) in receive.into_iter().enumerate() {
            take(read.into_iter().flatten().collect())?;
            let done = files.len().min((number + 1) * AT_ONCE);
            now.say(|| done as f64 / files.len() as f64, || format!("text {} of {}", thousands(done), thousands(files.len())));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use nyxara_index::read::*;

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!([0, 999, 1000, 1234567].map(thousands), ["0", "999", "1,000", "1,234,567"]);
    }

    #[test]
    fn a_row_knows_its_folder() {
        let row = |path: &str| Row { path: path.into(), ending: String::new(), size: 0, stored: 0, at: 0, hash: 0, known: true, digest: String::new() };
        assert_eq!((row("a.rpf/data/x.txt").split(), row("x").split()), (("a.rpf/data", "x.txt"), ("", "x")));
    }
}
