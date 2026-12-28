//! The tasks that write a changed copy of an archive. The archive itself is never changed.

use nyxara_core::context::{files_in, hash_digits, Ctx, Found};
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::rpf::{Archive, Entry};
use nyxara_core::write::{self, Change};
use std::io::{BufWriter, Write};
use std::path::Path;

fn load(file: &Path) -> Result<Vec<u8>> {
    std::fs::read(file).with_context(|| format!("reading {}", file.display()))
}

/// New contents for this file.
fn new_contents(entry: &Entry, bytes: Vec<u8>) -> Change {
    Change { name: entry.name, short: entry.short, kind: entry.kind, raw: entry.kind == Some(0), first: None, bytes }
}

/// A file with this name, whether there is one already or not.
fn named(ctx: &Ctx, name: &str, bytes: Vec<u8>) -> Change {
    let (name, ty, hash32) = write::naming(&ctx.exe, name);
    Change { name, short: hash32, kind: ty, raw: ty == Some(0), first: None, bytes }
}

pub fn replace(ctx: &Ctx, path: &str, file: &Path, out: &Path) -> Result<()> {
    let found = ctx.follow(path)?;
    let entry = found.entry.as_ref().context("this is an archive, not a file in one")?;
    let change = new_contents(entry, load(file)?);
    save(ctx, found, vec![change], out)
}

pub fn add(ctx: &Ctx, path: &str, name: &str, file: &Path, out: &Path) -> Result<()> {
    let found = archive(ctx, path)?;
    save(ctx, found, vec![named(ctx, name, load(file)?)], out)
}

pub fn repack(ctx: &Ctx, path: &str, folder: &Path, out: &Path) -> Result<()> {
    let found = archive(ctx, path)?;
    let changes = files_in(folder, true)?.iter().map(|file| {
        let name = file.strip_prefix(folder)?.to_string_lossy().replace('\\', "/");
        // `extract` calls a file without a known name by its hash and an ending it guessed
        let hash = hash_digits(name.split('.').next().unwrap_or_default());
        let old = found.archive.entries.iter().find(|entry| Some(entry.name) == hash);
        let bytes = load(file)?;
        Ok(old.map_or_else(|| named(ctx, &name, bytes.clone()), |entry| new_contents(entry, bytes.clone())))
    }).collect::<Result<_>>()?;
    save(ctx, found, changes, out)
}

fn archive(ctx: &Ctx, path: &str) -> Result<Found> {
    let found = ctx.follow(path)?;
    ensure!(found.entry.is_none(), "{path} is a file in an archive, not an archive");
    Ok(found)
}

/// Writes the outermost archive to `out` with `changes` in the innermost one, and reads them back from there.
fn save(ctx: &Ctx, found: Found, changes: Vec<Change>, out: &Path) -> Result<()> {
    let Found { mut outer, mut archive, .. } = found;
    if out.exists() && out.canonicalize()? == archive.path.canonicalize()? {
        bail!("{} cannot be replaced while it is read: choose another file for the copy", out.display());
    }
    let (count, label) = (changes.len(), archive.label.clone());
    let wanted: Vec<(u64, Vec<u8>)> = changes.iter().map(|change| (change.name, change.bytes.clone())).collect();
    let way: Vec<Entry> = outer.iter().map(|(_, entry)| entry.clone()).collect();

    let mut changes = changes;
    while let Some((around, entry)) = outer.pop() {
        let mut inner = Vec::new();
        write::rebuild(&ctx.exe, &archive, changes, &mut inner)?;
        changes = vec![Change { raw: true, ..new_contents(&entry, inner) }];
        archive = around;
    }
    let writing = || format!("writing {}", out.display());
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder).with_context(writing)?;
    }
    let mut file = BufWriter::new(std::fs::File::create(out).with_context(writing)?);
    write::rebuild(&ctx.exe, &archive, changes, &mut file)?;
    file.flush().and_then(|()| file.get_ref().sync_all()).with_context(writing)?;

    let mut written = write::read_back(&ctx.exe, out)?;
    for step in way {
        let entry = written.entries.iter().find(|entry| (entry.name, entry.kind) == (step.name, step.kind)).context("an archive is missing in what was written")?;
        written = written.nested(&ctx.exe, entry, &ctx.name(entry))?;
    }
    for (name, bytes) in &wanted {
        ensure!(has(ctx, &written, *name, bytes)?, "{name:016x} was not written right");
    }
    if ctx.json {
        println!("{}", serde_json::json!({ "written": out, "changed": count, "archive": label }));
    } else {
        println!("{} is written, with {count} changed files in {label}", out.display());
    }
    Ok(())
}

/// Whether a file with this name (there can be two) has these contents.
fn has(ctx: &Ctx, archive: &Archive, name: u64, bytes: &[u8]) -> Result<bool> {
    for entry in archive.entries.iter().filter(|entry| entry.name == name) {
        // an archive is not compressed, but filled up with zeros
        let contents = archive.read(&ctx.exe, entry)?;
        if contents == bytes || archive.is_archive(entry) && contents.starts_with(bytes) {
            return Ok(true);
        }
    }
    Ok(false)
}
