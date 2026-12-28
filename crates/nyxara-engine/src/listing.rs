//! The tasks that show what is in an archive, save files from it or check it.

use nyxara_core::context::{claim, safe, Ctx};
use nyxara_core::error::{bail, Result};
use nyxara_core::names::fits;
use nyxara_core::rpf::{Archive, Entry};
use nyxara_core::{inspect, kind, rescue, rpf, verify as check};
use nyxara_engine::pack;
use nyxara_formats::bink::Film;
use nyxara_index::read;
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufWriter, Stdout, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

fn output() -> BufWriter<Stdout> {
    BufWriter::with_capacity(1 << 20, std::io::stdout())
}

fn hex(number: u64) -> String {
    format!("{number:016x}")
}

/// Describes an archive, or a film in one.
pub fn info(ctx: &Ctx, path: &str) -> Result<()> {
    let (archive, entry) = ctx.open(path)?;
    if let Some(entry) = entry {
        let name = ctx.name(&entry);
        if kind::of(ctx.ending(&entry), &name) != Some("film") {
            bail!("{path} is a file in an archive. `info` describes archives and films; `ls` has the size and place of every file");
        }
        return about_film(ctx, path, &nyxara_engine::serve::film(&archive, &entry)?);
    }
    let (header, files) = (&archive.header, &archive.entries);
    let table = archive.table(&ctx.exe)?;
    let count = |right: fn(&Entry) -> bool| files.iter().filter(|file| right(file)).count();
    let (encrypted, packed) = (count(|file| file.cipher.is_some()), count(|file| !file.chunks.is_empty()));
    let named = files.iter().filter(|file| ctx.names.get(file.name).is_some()).count();
    let bytes: u64 = files.iter().map(|file| file.size).sum();
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    for file in files {
        let ty = file.kind.map_or("none".to_string(), |ty| ctx.exe.ext(ty).map_or_else(|| format!("type {ty}"), str::to_string));
        *types.entry(ty).or_default() += 1;
    }
    let mut out = output();
    if ctx.json {
        let columns: Vec<Value> = table.columns.iter().map(|column| json!({ "hash": hex(column.hash), "values": column.values, "stride": column.width })).collect();
        writeln!(out, "{}", json!({
            "archive": archive.label, "id": hex(header.id()), "platform": archive.platform.name, "entries": files.len(),
            "toc_size": header.size(), "toc_end": header.trailer(), "toc_cipher": header.cipher(),
            "encrypted": encrypted, "compressed": packed, "named": named, "decoded_bytes": bytes, "types": types, "columns": columns,
        }))?;
        return Ok(out.flush()?);
    }
    let types: Vec<String> = types.iter().map(|(ty, count)| format!("{count} {ty}")).collect();
    let cipher = match header.cipher() { 0 => "not encrypted".to_string(), cipher => format!("encrypted, type {}", cipher >> 1) };
    writeln!(out, "{} ({}, id {})", archive.label, archive.platform.name, hex(header.id()))?;
    writeln!(out, "  table of contents: {} bytes, {cipher}", header.size())?;
    writeln!(out, "  {} files with {} MB: {named} with a known name, {packed} compressed, {encrypted} encrypted", files.len(), bytes >> 20)?;
    writeln!(out, "  by type: {}", types.join(", "))?;
    for column in &table.columns {
        writeln!(out, "  column {}: {} values of {} bytes", hex(column.hash), column.values, column.width)?;
    }
    Ok(out.flush()?)
}

fn about_film(ctx: &Ctx, path: &str, film: &Film) -> Result<()> {
    if ctx.json {
        println!("{}", film.as_json());
        return Ok(());
    }
    let seconds = film.seconds().round() as u64;
    println!("{path} ({})", film.sort);
    println!("  {} x {}, {}:{:02} long, {} pictures at {:.4} a second, {} of them whole", film.width, film.height, seconds / 60, seconds % 60, film.pictures,
        f64::from(film.speed[0]) / f64::from(film.speed[1]), film.whole_pictures);
    for track in &film.tracks {
        println!("  sound track {}: {} samples a second, {}", track.number, track.rate, if track.stereo { "stereo" } else { "mono" });
    }
    if !film.complete {
        println!("  it is not complete");
    }
    Ok(())
}

/// How `ls` shows files.
#[derive(clap::Args, Default)]
pub struct Look {
    /// With sizes, place, storage and hashes
    #[arg(short = 'l', long = "long")]
    pub everything: bool,
    /// The files of archives in it too
    #[arg(short = 'r', long = "recursive")]
    pub inner: bool,
    /// As a table with the size and sort of each file
    #[arg(long = "pretty", conflicts_with_all = ["everything", "json"])]
    pub table: bool,
    /// No more files than this
    #[arg(long = "limit", value_name = "FILES")]
    pub most: Option<usize>,
}

pub fn list(ctx: &Ctx, path: &str, look: &Look) -> Result<()> {
    let mut out = output();
    let mut left = look.most.unwrap_or(usize::MAX);
    if look.table {
        writeln!(out, "{:>10}  {:<12} NAME", "SIZE", "SORT")?;
    }
    list_archive(ctx, &ctx.open(path)?.0, look, &mut left, &mut out)?;
    Ok(out.flush()?)
}

fn list_archive(ctx: &Ctx, archive: &Archive, look: &Look, left: &mut usize, out: &mut impl Write) -> Result<()> {
    for entry in &archive.entries {
        if *left == 0 {
            return Ok(());
        }
        *left -= 1;
        let name = ctx.name(entry);
        let path = format!("{}/{name}", archive.label);
        if ctx.json {
            writeln!(out, "{}", as_json(ctx, &path, entry))?;
        } else if look.table {
            let sort = if archive.is_archive(entry) { Some("archive") } else { kind::of(ctx.ending(entry), &name) };
            writeln!(out, "{:>10}  {:<12} {path}", readable(entry.size), sort.unwrap_or("-"))?;
        } else if look.everything {
            let storage = [if entry.cipher.is_some() { "E" } else { "-" }.to_string(), if entry.chunks.is_empty() { "-".into() } else { format!("Z{}", entry.chunks.len()) }].concat();
            let short = entry.short.map_or("-".repeat(8), |hash| format!("{hash:08x}"));
            let digest = entry.digest.map_or("-".repeat(16), hex);
            writeln!(out, "{:>12} {:>12} {:>14x} {storage:<6} {short} {digest} {path}", entry.size, entry.stored, entry.at)?;
        } else {
            writeln!(out, "{path}")?;
        }
        if look.inner && archive.is_archive(entry) {
            list_archive(ctx, &archive.nested(&ctx.exe, entry, &name)?, look, left, out)?;
        }
    }
    Ok(())
}

/// A size as people say it.
pub fn readable(bytes: u64) -> String {
    let (mut size, mut unit) = (bytes as f64, 0);
    while size >= 1000.0 && unit < 4 {
        (size, unit) = (size / 1024.0, unit + 1);
    }
    let unit = ["B", "KB", "MB", "GB", "TB"][unit];
    if unit == "B" { format!("{bytes} B") } else if size < 10.0 { format!("{size:.1} {unit}") } else { format!("{size:.0} {unit}") }
}

fn as_json(ctx: &Ctx, path: &str, entry: &Entry) -> Value {
    let mut about = inspect::entry_json(ctx, entry);
    about["path"] = path.into();
    about
}

/// Says all there is to say about an archive, damaged or not, or about a file in one.
pub fn inspect(ctx: &Ctx, path: &str) -> Result<()> {
    if !Path::new(path).is_file() {
        let (archive, Some(entry)) = ctx.open(path)? else {
            let (outer, _) = path.trim_end_matches('/').rsplit_once('/').unwrap_or_default();
            let (outer, archive) = (ctx.open_archive(outer)?, ctx.open_archive(path)?);
            return show_inspection(ctx, &inspect::Inspection::of(ctx, archive.label, archive.start..archive.start + archive.len, outer.source, &archive.path));
        };
        let stored = archive.read_raw(&entry)?;
        let mut about = as_json(ctx, path, &entry);
        about["looks"] = inspect::looks(&stored).word().into();
        about["bits"] = ((inspect::entropy(&stored) * 1000.0).round() / 1000.0).into();
        println!("{}", if ctx.json { about.to_string() } else { serde_json::to_string_pretty(&about)? });
        return Ok(());
    }
    show_inspection(ctx, &inspect::Inspection::file(ctx, Path::new(path))?)
}

fn show_inspection(ctx: &Ctx, about: &inspect::Inspection) -> Result<()> {
    let mut out = output();
    if ctx.json {
        writeln!(out, "{}", about.as_json(ctx))?;
        return Ok(out.flush()?);
    }
    writeln!(out, "{}: {}", about.label, readable(about.bytes))?;
    for field in about.header.iter().flat_map(inspect::fields) {
        let digits = field.bytes.min(8) * 2;
        writeln!(out, "  0x{:02X}  {:<42} 0x{:0digits$X} ({})", field.at, field.name.unwrap_or("not known"), field.value, field.value)?;
    }
    writeln!(out, "  the table of contents is {} ({:.2} bits a byte)", about.looks.word(), about.bits)?;
    if let Some(files) = &about.files {
        writeln!(out, "  {} files, {} columns", files.len(), about.columns.len())?;
    }
    for problem in &about.problems {
        writeln!(out, "  problem: {problem}")?;
    }
    if about.problems.is_empty() {
        writeln!(out, "  no problems")?;
    }
    Ok(out.flush()?)
}

/// Gets files out of an archive without its table of contents.
pub fn rescue(ctx: &Ctx, path: &Path, folder: Option<&Path>, any: bool) -> Result<()> {
    let readable_table = inspect::Inspection::file(ctx, path)?.files.is_some();
    if readable_table && !any {
        bail!("the table of contents of {} can be read, so `extract` gets every file out of it with its name. --any looks for files without it all the same", path.display());
    }
    let (source, bytes) = rpf::map(path)?;
    let archive = source.whole();
    let mut found = rescue::scan(archive, &|done| eprintln!("progress {done} {bytes}"));
    // films lie in an archive as they are; what looks packed in one is none
    let films = Film::scan(archive);
    found.retain(|one| !films.iter().any(|(at, length)| (*at..at + length).contains(&one.at.start)));
    let saved = AtomicUsize::new(0);
    let rows: Vec<Value> = found.par_iter().map(|one| {
        let contents = match one.read(archive) {
            Ok(contents) => contents,
            Err(why) => return json!({ "at": one.at.start, "error": format!("{why:#}") }),
        };
        let name = format!("{:010x}{}.{}", one.at.start, contents.name.as_deref().map(|name| format!("_{name}")).unwrap_or_default(), contents.ending.as_deref().unwrap_or("bin"));
        let written = folder.map(|folder| {
            let file = folder.join(safe(&name).replace('/', "_"));
            std::fs::create_dir_all(folder).and_then(|()| std::fs::write(file, &contents.bytes))
        });
        saved.fetch_add(usize::from(matches!(written, Some(Ok(())))), Ordering::Relaxed);
        json!({
            "file": name, "at": one.at.start, "stored": one.at.len(), "size": contents.bytes.len(), "name": contents.name, "type": contents.ending,
            "resource": one.resource, "virtual": contents.first, "chunks": one.chunks(), "missing": contents.missing,
            "error": written.and_then(Result::err).map(|why| why.to_string()),
        })
    }).collect();
    let mut rows = rows;
    for (at, length) in films {
        let bytes = &archive[at..at + length];
        let (name, film) = (format!("{at:010x}.bk2"), Film::read(bytes, length as u64));
        let written = folder.map(|folder| std::fs::create_dir_all(folder).and_then(|()| std::fs::write(folder.join(&name), bytes)));
        saved.fetch_add(usize::from(matches!(written, Some(Ok(())))), Ordering::Relaxed);
        let whole = u64::from(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])) + 8;
        rows.push(json!({
            "file": name, "at": at, "stored": length, "size": length, "name": null, "type": "bk2", "resource": false, "virtual": 0, "chunks": 0, "missing": whole.saturating_sub(length as u64),
            "film": film.ok().map(|film| film.as_json()), "error": written.and_then(Result::err).map(|why| why.to_string()),
        }));
    }
    rows.sort_by_key(|row| row["at"].as_u64());
    let mut out = output();
    if let Some(folder) = folder.filter(|_| !rows.is_empty()) {
        std::fs::write(folder.join("rescued.jsonl"), rows.iter().map(|row| format!("{row}\n")).collect::<String>())?;
    }
    for row in &rows {
        if ctx.json {
            writeln!(out, "{row}")?;
        } else {
            writeln!(out, "{:>10}  {}{}", readable(row["size"].as_u64().unwrap_or(0)), row["file"].as_str().unwrap_or("?"), row["missing"].as_u64().filter(|&bytes| bytes > 0).map(|bytes| format!("  ({bytes} bytes are missing)")).unwrap_or_default())?;
        }
    }
    out.flush()?;
    eprintln!("Found: {}. Saved: {}. Encrypted files cannot be found this way, and of those that are not compressed only films.", rows.len(), saved.into_inner());
    Ok(())
}

pub fn catalog(ctx: &Ctx, path: &str) -> Result<()> {
    let file = Path::new(path);
    let rows = if file.is_file() && path.to_ascii_lowercase().ends_with(".ttpf") {
        read::textures(ctx, file, &file.file_name().unwrap_or_default().to_string_lossy())?
    } else {
        read::rows(ctx, &read::archives(ctx, ctx.open(path)?.0, &|_, _| ()))
    };
    let mut out = output();
    for row in rows {
        writeln!(out, "{}\t{}\t{}\t{}\t{}\t{:016x}\t{}\t{}", row.path, row.ending, row.size, row.stored, row.at, row.hash, u8::from(row.known), row.digest)?;
    }
    Ok(out.flush()?)
}

pub fn texts(ctx: &Ctx, path: &str) -> Result<()> {
    let archives = ctx.with_inner(ctx.open(path)?.0);
    let mut out = output();
    read::texts(ctx, &archives, &read::labels(ctx), &|_, _| (), |texts| {
        for text in &texts {
            writeln!(out, "{}", json!([text.path, format!("{:08x}", text.key), text.label, text.text]))?;
        }
        Ok(())
    })?;
    Ok(out.flush()?)
}

pub fn strings(ctx: &Ctx, path: &str, least: usize) -> Result<()> {
    let contents = if Path::new(path).is_file() { std::fs::read(path)? } else { ctx.read(path)? };
    let (mut out, mut seen) = (output(), HashSet::new());
    for text in contents.split(|&letter| letter != b' ' && !letter.is_ascii_graphic()) {
        if text.len() >= least && seen.insert(text) {
            out.write_all(&[text, b"\n"].concat())?;
        }
    }
    Ok(out.flush()?)
}

pub fn table(ctx: &Ctx, path: &str) -> Result<()> {
    Ok(std::io::stdout().write_all(&ctx.open_archive(path)?.table(&ctx.exe)?.bytes)?)
}

pub fn contents(ctx: &Ctx, path: &str, raw: bool) -> Result<()> {
    let contents = match ctx.open(path)? {
        (archive, Some(entry)) if raw => archive.read_raw(&entry)?,
        _ => ctx.read(path)?,
    };
    Ok(std::io::stdout().write_all(&contents)?)
}

pub fn extract(ctx: &Ctx, path: &str, folder: &Path, pattern: &str, recursive: bool) -> Result<()> {
    let save = |archive: &Archive, entry: &Entry, folder: &Path| -> Result<()> {
        let contents = archive.read(&ctx.exe, entry)?;
        let mut name = ctx.name(entry);
        if entry.kind.is_none() && ctx.names.get(entry.name).is_none() {
            name.extend([".", rescue::ending(&contents).unwrap_or("bin")]);
        }
        let file = folder.join(safe(&name));
        claim(&file, &format!("{}/{name}", archive.label))?;
        std::fs::create_dir_all(file.parent().unwrap_or(folder))?;
        Ok(std::fs::write(file, contents)?)
    };
    let (saved, failed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let count = |archive: &Archive, entry: &Entry, result: Result<()>| {
        if let Err(error) = &result {
            eprintln!("{}/{}: {error:#}", archive.label, ctx.name(entry));
        }
        if result.is_ok() { &saved } else { &failed }.fetch_add(1, Ordering::Relaxed);
    };
    match ctx.open(path)? {
        (archive, Some(entry)) => count(&archive, &entry, save(&archive, &entry, folder)),
        (archive, None) => {
            let archives = if recursive { ctx.with_inner(archive) } else { vec![archive] };
            for archive in &archives {
                let folder = folder.join(safe(&archive.label));
                archive.entries.par_iter().filter(|entry| !(recursive && archive.is_archive(entry)) && fits(pattern, &ctx.name(entry)))
                    .for_each(|entry| count(archive, entry, save(archive, entry, &folder)));
            }
        }
    }
    let (saved, failed) = (saved.into_inner(), failed.into_inner() + ctx.failed.load(Ordering::Relaxed));
    if ctx.json { println!("{}", json!({ "extracted": saved, "failed": failed })) } else { println!("{saved} files saved, {failed} failed") }
    if failed > 0 {
        bail!("{failed} files could not be saved");
    }
    Ok(())
}

pub fn verify(ctx: &Ctx, path: &str, data: bool, deep: bool) -> Result<()> {
    let archives = if Path::new(path).is_dir() { ctx.archives(Path::new(path))? } else { ctx.with_inner(ctx.open_archive(path)?) };
    let data = data || deep;
    // reading a file as what it is, which `mod check` does as well
    let readable = |entry: &Entry, contents: &[u8]| {
        let name = ctx.name(entry);
        pack::unreadable(ctx.exe.platform, contents, &name, entry.first).filter(|_| deep).map(|problem| format!("{name}: {problem}"))
    };
    let (mut out, mut problems, mut notes) = (output(), ctx.failed.load(Ordering::Relaxed), 0);
    for archive in &archives {
        let (wrong, remarks) = check::archive(&ctx.exe, &ctx.names, archive, data.then_some(&readable));
        let lines = wrong.iter().map(|line| ("problem", line)).chain(remarks.iter().map(|line| ("note", line)));
        for (kind, line) in lines {
            if ctx.json {
                writeln!(out, "{}", json!({ "archive": archive.label, kind: line }))?;
            } else {
                writeln!(out, "{}: {}{line}", archive.label, if kind == "note" { "note: " } else { "" })?;
            }
        }
        problems += wrong.len();
        notes += remarks.len();
    }
    let files: usize = archives.iter().map(|archive| archive.entries.len()).sum();
    if ctx.json {
        writeln!(out, "{}", json!({ "archives": archives.len(), "entries": files, "decoded": data, "read": deep, "problems": problems, "notes": notes }))?;
    } else {
        let what = match (data, deep) { (_, true) => ", all unpacked and read", (true, _) => ", all unpacked", _ => "" };
        writeln!(out, "{} archives with {files} files{what}: {problems} problems, {notes} notes", archives.len())?;
    }
    out.flush()?;
    if problems > 0 {
        bail!("{problems} problems");
    }
    Ok(())
}

pub fn verify_store(path: &str, problems: &[String], as_json: bool) -> Result<()> {
    let mut out = output();
    for problem in problems {
        if as_json { writeln!(out, "{}", json!({ "store": path, "problem": problem }))? } else { writeln!(out, "{path}: {problem}")? }
    }
    if as_json { writeln!(out, "{}", json!({ "stores": 1, "problems": problems.len() }))? } else { writeln!(out, "1 texture store: {} problems", problems.len())? }
    out.flush()?;
    if !problems.is_empty() {
        bail!("{} problems", problems.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nyxara_core::write::{self, Change};
    use nyxara_engine::listing::*;
    use nyxara_engine::tests::game;

    #[test]
    fn sizes_are_easy_to_read() {
        assert_eq!([0, 999, 1000, 1536, 20 << 20, 5 << 40].map(readable), ["0 B", "999 B", "1.0 KB", "1.5 KB", "20 MB", "5.0 TB"]);
    }

    #[test]
    fn contents_have_an_ending() {
        for (contents, right) in [(&b"9FPR...."[..], "rpf"), (b"\xEF\xBB\xBF<?xml", "xml"), (b"PSIN\0", "pso"), (b"\0\x01", "bin"), (b"", "bin")] {
            assert_eq!(rescue::ending(contents).unwrap_or("bin"), right);
        }
    }

    /// A small archive of the player's game: it reads, its signature is right until a byte changes, and after Nyxara
    /// has rebuilt it, the check says that this is why the signature is wrong.
    #[test]
    fn a_real_archive_passes_the_check() {
        let Some((folder, ctx)) = game() else { return };
        let original = folder.join("appdata0.rpf");
        let archive = Archive::open(&ctx.exe, &original).unwrap();
        let contents: Vec<Vec<u8>> = archive.entries.iter().map(|entry| archive.read(&ctx.exe, entry).unwrap()).collect();
        assert_eq!(contents.iter().map(|contents| &contents[..4]).collect::<Vec<_>>(), [b"PSIN", b"PSIN"]);
        assert_eq!(check::archive(&ctx.exe, &ctx.names, &archive, None).0, [""; 0]);
        assert!(ctx.open(&folder.join("common.rpf/data/version.txt").to_string_lossy()).unwrap().1.is_some());

        let file = std::env::temp_dir().join(format!("nyxara-check-{}.rpf", std::process::id()));
        let result = |bytes: &[u8]| {
            std::fs::write(&file, bytes).unwrap();
            let archive = Archive::open(&ctx.exe, &file).unwrap();
            (archive.header.cipher(), check::archive(&ctx.exe, &ctx.names, &archive, None))
        };
        let mut bytes = std::fs::read(&original).unwrap();
        bytes[archive.header.size() - 1] ^= 1;
        let (_, (problems, _)) = result(&bytes);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("signature does not match"), "{problems:?}");

        let first = &archive.entries[0];
        let change = Change { name: first.name, short: first.short, kind: first.kind, bytes: contents[0].clone(), raw: false, first: None };
        let mut rebuilt = Vec::new();
        write::rebuild(&ctx.exe, &archive, vec![change], &mut rebuilt).unwrap();
        let (cipher, (problems, notes)) = result(&rebuilt);
        std::fs::remove_file(&file).unwrap();
        assert_eq!((cipher, problems.len()), (archive.header.cipher(), 0));
        assert!(notes.iter().any(|note| note.starts_with("signature does not match: Nyxara wrote")), "{notes:?}");
    }

    /// Every so many files of the game (NYXARA_STEP) unpack.
    #[test]
    #[ignore = "reads much of the game: NYXARA_GAME_DIR=... cargo test --release -- --ignored"]
    fn files_of_every_archive_unpack() {
        let Some((folder, ctx)) = game() else { return };
        let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(20);
        // all in one list, for most archives are too small to keep every thread busy
        let archives = ctx.archives(&folder).unwrap();
        let files = archives.iter().flat_map(|archive| archive.entries.iter().map(move |entry| (archive, entry)));
        let files: Vec<_> = files.filter(|(archive, entry)| entry.size < 64 << 20 && !archive.is_archive(entry)).step_by(step).collect();
        println!("{} files", files.len());
        files.into_par_iter().for_each(|(archive, entry)| {
            let contents = archive.read(&ctx.exe, entry).unwrap_or_else(|error| panic!("{}/{:016x}: {error:#}", archive.label, entry.name));
            assert_eq!(contents.len() as u64, entry.size, "{}/{:016x}", archive.label, entry.name);
        });
    }
}
