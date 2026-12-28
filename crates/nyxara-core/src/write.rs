//! Writes an archive anew with files replaced or added.
//!
//! Files that stay are copied as they are stored. New contents are stored the way the game stores that
//! kind of file (`Form`), since it reads each kind in its own way; they are not encrypted. The table of
//! contents is built first, with empty places; its length then shows where the files go, and the places
//! are filled in. It is encrypted as it was (`seal`).
//!
//! The signature cannot be made anew. It stays, but it is no longer right: the game takes such an archive
//! only from a mod loader that turns the check off.

use flate2::Compression;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use nyxara_core::bytes::{pad, Numbers};
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::exe::Exe;
use nyxara_core::hash;
use nyxara_core::rpf::{Archive, Chunk, Entry, Spot, PLACES};
use nyxara_core::table::{self, holds, Holds, Lists, Table, COLUMN, HEADER};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::ops::Range;
use std::path::Path;

/// New contents for the file with this name and type; without such a file, one is added.
#[derive(Clone)]
pub struct Change {
    pub kind: Option<u8>,
    pub name: u64,
    pub short: Option<u32>,
    pub bytes: Vec<u8>,
    /// The size of a resource's first block, if it is known to be another than before.
    pub first: Option<u64>,
    /// Do not compress.
    pub raw: bool,
}

/// The ways the game stores a file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Form {
    /// As it is: sounds, and archives in archives.
    Plain,
    /// Compressed as a whole.
    Deflate,
    /// In chunks of 64 KiB, described in this format.
    Chunks(u8),
    /// 16 zeros, then the chunks of each of its blocks, described in this format.
    Resource(u8),
}

impl Form {
    fn of(entry: &Entry, resource: bool) -> Form {
        match entry.chunk_form {
            format if resource => Form::Resource(format),
            0 if entry.deflate => Form::Deflate,
            0 => Form::Plain,
            format => Form::Chunks(format),
        }
    }
}

const CHUNK: usize = 0x1_0000;
const RESOURCE_LEAD: usize = 16;

/// The chunks of a file, one after another.
struct Packed {
    bytes: Vec<u8>,
    /// the bytes before the first chunk
    lead: usize,
    format: u8,
    list: Vec<u64>,
}

impl Packed {
    /// Adds a chunk, compressed if that makes it smaller.
    fn add(&mut self, piece: &[u8], compress: bool) -> Result<()> {
        let start = self.bytes.len();
        let mut codec = Chunk::AS_IS;
        if compress {
            let mut zlib = ZlibEncoder::new(&mut self.bytes, Compression::best());
            zlib.write_all(piece)?;
            zlib.finish()?;
            codec = Chunk::ZLIB;
        }
        if !compress || self.bytes.len() - start >= piece.len() {
            self.bytes.truncate(start);
            self.bytes.extend_from_slice(piece);
            codec = Chunk::AS_IS;
        }
        let stored = self.bytes.len() - start;
        pad(&mut self.bytes, 16);
        let chunk = Chunk { stored: stored as u32, zeros: (self.bytes.len() - start - stored) as u32, unpacked: piece.len() as u32, method: codec };
        self.list.push(chunk.to_word(self.format, (start - self.lead) as u64)?);
        Ok(())
    }
}

/// How the game cuts a block of a resource: into the largest chunks its format has, then the rest without
/// what goes over 64 KiB, then that. It loads each chunk into one piece of memory, so this has to be exact.
fn cut(block: &[u8], largest: usize) -> impl Iterator<Item = &[u8]> {
    let (whole, rest) = block.split_at(block.len() / largest * largest);
    let (even, odd) = rest.split_at(rest.len() / CHUNK * CHUNK);
    whole.chunks(largest).chain([even, odd]).filter(|piece| !piece.is_empty())
}

/// What a value leads to.
#[derive(Clone)]
enum Leads {
    Nowhere,
    Chunks(Vec<u64>),
    /// To the list at `list` in the old table, where the value itself stood at `from`.
    List { list: usize, from: usize },
}

/// A file's value in a column. Distances in it are 0 until it is written.
#[derive(Clone)]
struct Value {
    column: usize,
    bytes: Vec<u8>,
    leads: Leads,
}

enum Contents {
    /// These bytes of the old archive.
    Old(Range<u64>),
    New(Vec<u8>),
}

impl Contents {
    fn len(&self) -> u64 {
        match self {
            Contents::Old(place) => place.end - place.start,
            Contents::New(bytes) => bytes.len() as u64,
        }
    }
}

/// A file of the new archive.
struct Item {
    values: Vec<Value>,
    contents: Contents,
    spot: Spot,
    /// it starts at a multiple of this
    align: u64,
}

/// The values that file `file` has in `table`.
fn values(table: &Table, file: usize) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    for (column, described) in table.columns.iter().enumerate() {
        let Some(at) = table.value(file, column)? else { continue };
        let mut bytes = table.bytes[at..at + described.width].to_vec();
        let mut list = |lead: usize| {
            let distance = bytes.u32_at(lead)?;
            bytes[lead..lead + 4].fill(0);
            Ok::<_, nyxara_core::error::Error>(Leads::List { list: at + distance as usize, from: at })
        };
        let leads = match holds(described.hash) {
            Some(Holds::ChunkList) => { list(0)?; Leads::Chunks(table.chunk_list(at)?) }
            Some(Holds::Blocks) => list(0)?,
            Some(Holds::List(lead)) => list(lead)?,
            Some(Holds::Itself) | None => Leads::Nowhere,
        };
        all.push(Value { column, bytes, leads });
    }
    Ok(all)
}

/// The new archive before it is written.
struct Plan {
    table: Vec<u8>,
    items: Vec<Item>,
}

/// Whether `rebuild` can do this. It works out everything but writes nothing.
pub fn check(exe: &Exe, archive: &Archive, changes: Vec<Change>) -> Result<()> {
    plan(exe, archive, changes).map(drop)
}

/// Writes `archive` with `changes` to `out`.
pub fn rebuild(exe: &Exe, archive: &Archive, changes: Vec<Change>, out: &mut dyn Write) -> Result<()> {
    let Plan { mut table, mut items } = plan(exe, archive, changes)?;
    if archive.header.cipher() != 0 {
        let block = archive.source.bytes(archive.start + HEADER as u64, 16)?;
        nyxara_core::seal::table(exe, &block.part(0)?, &mut table).with_context(|| format!("encrypting the table of contents of {}", archive.label))?;
    }
    out.write_all(&table)?;
    let mut at = table.len() as u64;
    items.sort_by_key(|item| item.spot.at);
    for item in &items {
        let gap = item.spot.at.checked_sub(at).context("two files at the same place")?;
        std::io::copy(&mut std::io::Read::take(std::io::repeat(0), gap), out)?;
        match &item.contents {
            Contents::New(bytes) => out.write_all(bytes)?,
            Contents::Old(place) => {
                const PIECE: u64 = 8 << 20;
                for from in place.clone().step_by(PIECE as usize) {
                    let len = (place.end - from).min(PIECE);
                    out.write_all(&archive.source.bytes(archive.start + from, len as usize)?)?;
                }
            }
        }
        at = item.spot.at + item.contents.len();
    }
    Ok(())
}

fn plan(exe: &Exe, archive: &Archive, changes: Vec<Change>) -> Result<Plan> {
    let old = archive.table(exe)?;
    let lists = old.lists().with_context(|| format!("the table of contents of {} cannot be written anew", archive.label))?;
    let entries = &archive.entries;
    ensure!(old.column(table::NAME).is_some(), "{} does not say what its files are called", archive.label);
    let resource = old.column(table::RESOURCE_PLACE);
    let forms: Vec<Form> = entries.iter().enumerate().map(|(file, entry)| {
        let resource = resource.map_or(Ok(None), |column| old.value(file, column))?.is_some();
        Ok(Form::of(entry, resource))
    }).collect::<Result<_>>()?;

    let (mut replaced, added) = sort_out(exe, archive, changes)?;
    let mut items = Vec::with_capacity(entries.len() + added.len());
    for (file, entry) in entries.iter().enumerate() {
        let values = values(&old, file)?;
        // as even a place as before, up to 64 KiB
        let align = 1 << entry.at.trailing_zeros().clamp(4, 16);
        items.push(match replaced.remove(&file) {
            Some(change) => new_item(&old, values, change, forms[file], align).with_context(|| format!("replacing {:016x} in {}", entry.name, archive.label))?,
            None => {
                let spot = Spot { at: 0, stored: entry.stored, size: entry.size, first: entry.first, kind: entry.kind.unwrap_or(0xFF), deflate: entry.deflate };
                Item { values, contents: Contents::Old(entry.at..entry.at + entry.stored), spot, align }
            }
        });
    }
    for change in added {
        let name = change.name;
        items.push(add(exe, &old, entries, &forms, change).with_context(|| format!("adding {name:016x} to {}", archive.label))?);
    }
    let (mut table, places) = build(&old, &lists, &items)?;
    lay_out(table.len() as u64, &mut items);
    for (item, (column, at)) in items.iter().zip(places) {
        let column = &old.columns[column];
        item.spot.write(column.hash, &mut table[at..at + column.width])?;
    }
    Ok(Plan { table, items })
}

/// Which file each change replaces, and the changes that add one.
///
/// Files are told apart by name and type, since two may share a name. A name that came without a known
/// ending has no type; it then means the file of that name whose type has no ending either.
fn sort_out(exe: &Exe, archive: &Archive, changes: Vec<Change>) -> Result<(HashMap<usize, Change>, Vec<Change>)> {
    let mut by_name: HashMap<u64, Vec<usize>> = HashMap::new();
    for (file, entry) in archive.entries.iter().enumerate() {
        by_name.entry(entry.name).or_default().push(file);
    }
    let changes: BTreeMap<_, _> = changes.into_iter().map(|change| ((change.name, change.kind), change)).collect();
    // those that name a type first, so that what is left over for the others is certain
    let (with, without): (Vec<_>, Vec<_>) = changes.into_values().partition(|change| change.kind.is_some());
    let (mut replaced, mut added) = (HashMap::new(), Vec::new());
    for mut change in with.into_iter().chain(without) {
        let same = by_name.get(&change.name).map_or(&[][..], Vec::as_slice);
        let mut found = same.iter().copied().find(|&file| archive.entries[file].kind == change.kind);
        if found.is_none() && change.kind.is_none() {
            let mut unnamed = same.iter().copied().filter(|&file| archive.entries[file].kind.is_some_and(|ty| exe.ext(ty).is_none()) && !replaced.contains_key(&file));
            found = unnamed.next();
            ensure!(unnamed.next().is_none(), "{} has several files called {:016x}, and their endings are not known: which one is meant?", archive.label, change.name);
        }
        match found {
            Some(file) => {
                change.kind = archive.entries[file].kind;
                replaced.insert(file, change);
            }
            None => added.push(change),
        }
    }
    added.sort_by_key(|change| (change.short.unwrap_or(0), change.name));
    Ok((replaced, added))
}

/// A file that was not there before, stored as the others of its type are.
fn add(exe: &Exe, old: &Table, entries: &[Entry], forms: &[Form], change: Change) -> Result<Item> {
    let mut alike = entries.iter().zip(forms).filter(|(entry, _)| entry.kind == change.kind).map(|(_, form)| *form);
    let first = alike.next();
    let usual = first.filter(|form| !matches!(form, Form::Resource(_))).or_else(|| alike.find(|form| !matches!(form, Form::Resource(_)))).or(first);
    let form = match usual {
        _ if change.kind == Some(0) || old.column(table::CHUNKS).is_none() => Form::Plain,
        Some(Form::Resource(_)) => {
            let kind = change.kind.and_then(|ty| exe.ext(ty)).map_or("files of this type".to_string(), |ending| format!(".{ending} files"));
            bail!("{kind} are resources, and Nyxara can only replace those, not add them")
        }
        Some(form @ (Form::Plain | Form::Chunks(_))) => form,
        Some(Form::Deflate) | None => Form::Chunks(if entries.iter().any(|entry| entry.chunk_form == 4) { 4 } else { 3 }),
    };
    let place = [table::PLACE, table::SHORT_PLACE].into_iter().find_map(|place| old.column(place)).context("the archive holds resources only")?;
    let mut values = Vec::new();
    let mut put = |column: Option<usize>, bytes: Vec<u8>| values.extend(column.map(|column| Value { column, bytes, leads: Leads::Nowhere }));
    put(old.column(table::NAME), change.name.to_le_bytes().to_vec());
    if let Some(short) = change.short {
        put(old.column(table::SHORT_HASH), short.to_le_bytes().to_vec());
    }
    put(Some(place), vec![0; old.columns[place].width]);
    new_item(old, values, change, form, 0x1000)
}

/// A file with new contents. `values` are those of the file it replaces, or the first ones of an added one.
/// It keeps them except for what depended on the old contents: cipher, chunks and digest.
fn new_item(old: &Table, mut values: Vec<Value>, change: Change, form: Form, align: u64) -> Result<Item> {
    values.retain(|value| ![table::CIPHER, table::CHUNKS, table::DIGEST].contains(&old.columns[value.column].hash));
    let (bytes, compress) = (change.bytes, !change.raw);
    let mut spot = Spot { at: 0, stored: 0, size: bytes.len() as u64, first: 0, kind: change.kind.unwrap_or(0xFF), deflate: form == Form::Deflate };
    let chunked = old.column(table::CHUNKS);
    let packed = |lead: usize, format: u8| Packed { bytes: vec![0; lead], lead, format, list: Vec::new() };
    let packed = match form {
        Form::Resource(format) => {
            let place = values.iter().find(|value| old.columns[value.column].hash == table::RESOURCE_PLACE).context("a resource without a resource's place")?;
            let before = Spot::read(table::RESOURCE_PLACE, &place.bytes)?;
            // Nothing in the contents says where the first block ends. With a second block, only contents of
            // the same length are safe, or those whose maker says it.
            let second = before.size - before.first;
            let virt = spot.size.checked_sub(second).filter(|&virt| second == 0 || virt == before.first || change.first == Some(virt));
            spot.first = virt.with_context(|| format!("it has to keep its length of {} bytes, but the new contents have {}", before.size, spot.size))?;
            ensure!(spot.first % 16 == 0 && (16..0x8000_0000).contains(&spot.first), "a resource's first block cannot have {} bytes", spot.first);
            let largest = match format {
                2 => 32 << 20,
                4 => 8 << 20,
                _ => bail!("a resource with chunks described in format {format}"),
            };
            let mut packed = packed(RESOURCE_LEAD, format);
            let (first, second) = bytes.split_at(spot.first as usize);
            for piece in cut(first, largest).chain(cut(second, largest)) {
                packed.add(piece, compress)?;
            }
            Some(packed)
        }
        Form::Chunks(format) if chunked.is_some() => {
            // the game has no larger file in the other format to learn from
            ensure!(format == 3 || bytes.len() <= CHUNK, "files in this archive can have {CHUNK} bytes at most, not {}", bytes.len());
            let mut packed = packed(0, format);
            for piece in bytes.chunks(CHUNK) {
                packed.add(piece, compress)?;
            }
            Some(packed)
        }
        _ => None,
    };
    let contents = match packed {
        Some(packed) => {
            let mut value = vec![0; 8];
            value[4..6].copy_from_slice(&u16::try_from(packed.list.len()).context("too many chunks")?.to_le_bytes());
            value[6..].copy_from_slice(&[8, packed.format]);
            values.push(Value { column: chunked.context("the archive has no chunks")?, bytes: value, leads: Leads::Chunks(packed.list) });
            packed.bytes
        }
        None => {
            let mut stored = bytes;
            if form == Form::Deflate {
                ensure!(compress, "this file has to be compressed");
                let mut deflate = DeflateEncoder::new(Vec::new(), Compression::best());
                deflate.write_all(&stored)?;
                stored = deflate.finish()?;
                ensure!(stored.len().next_multiple_of(16) < spot.size as usize, "this file has to be compressed, but its contents do not get smaller");
            }
            pad(&mut stored, 16);
            stored
        }
    };
    spot.stored = contents.len() as u64;
    Ok(Item { values, contents: Contents::New(contents), spot, align })
}

/// Gives each file its place behind the table: the old ones in their old order, then the new ones. As in
/// the game's archives, a file starts on a page of 4 KiB unless it fits into one with others.
fn lay_out(start: u64, items: &mut [Item]) {
    const PAGE: u64 = 0x1000;
    let mut order: Vec<&mut Item> = items.iter_mut().collect();
    order.sort_by_key(|item| match &item.contents { Contents::Old(place) => (false, place.start), Contents::New(_) => (true, 0) });
    let mut at = start;
    for item in order {
        at = at.next_multiple_of(item.align);
        if at % PAGE + item.spot.stored > PAGE {
            at = at.next_multiple_of(PAGE);
        }
        item.spot.at = at;
        at += item.spot.stored;
    }
}

fn set(bytes: &mut [u8], at: usize, number: usize) {
    bytes[at..at + 4].copy_from_slice(&(number as u32).to_le_bytes());
}

/// The table of contents for `items`, whose places are not known yet, and where each place goes: its
/// column and where its value stands.
fn build(old: &Table, lists: &[Lists], items: &[Item]) -> Result<(Vec<u8>, Vec<(usize, usize)>)> {
    // every value once, and for each file the number of its own in each column
    let columns = old.columns.len();
    let mut rows: Vec<Vec<&Value>> = vec![Vec::new(); columns];
    let mut numbers: Vec<Option<usize>> = vec![None; items.len() * columns];
    let mut known: HashMap<(usize, &[u8], usize), usize> = HashMap::new();
    for (file, item) in items.iter().enumerate() {
        for value in &item.values {
            let rows = &mut rows[value.column];
            let mut new = || { rows.push(value); rows.len() - 1 };
            let number = match value.leads {
                // places are different for each file, though that does not show yet
                _ if PLACES.contains(&old.columns[value.column].hash) => new(),
                Leads::Chunks(_) => new(),
                Leads::Nowhere => *known.entry((value.column, &value.bytes, 0)).or_insert_with(new),
                Leads::List { list, .. } => *known.entry((value.column, &value.bytes, list)).or_insert_with(new),
            };
            numbers[file * columns + value.column] = Some(number);
        }
    }
    let width = match rows.iter().map(Vec::len).max().unwrap_or(0) {
        0..0xFF => 1,
        0xFF..0xFFFF => 2,
        _ => 4,
    };

    let mut table = old.header.0.to_vec();
    let behind = put_chunks(old, items, &mut table)?;
    let described = table.len();
    table.extend(old.columns.iter().flat_map(|column| column.raw));
    let mut homes: Vec<Vec<usize>> = Vec::with_capacity(columns);
    let main = columns - old.header.trailer_columns();
    let mut trailer = 0;
    for section in [0..main, main..columns] {
        trailer = table.len();
        for own in numbers.chunks(columns.max(1)) {
            for number in &own[section.clone()] {
                table.extend_from_slice(&number.unwrap_or(usize::MAX).to_le_bytes()[..width]);
            }
        }
        pad(&mut table, 8);
        let values = table.len();
        for column in section.clone() {
            pad(&mut table, 8);
            let from = table.len() - values;
            set(&mut table, described + column * COLUMN + 8, rows[column].len());
            set(&mut table, described + column * COLUMN + 12, from);
            homes.push(rows[column].iter().map(|value| { table.extend(&value.bytes); table.len() - value.bytes.len() }).collect());
        }
        for column in section {
            let own = lists.iter().find(|lists| lists.column == column);
            put_lists(old, holds(old.columns[column].hash), own, &rows[column], &homes[column], &mut table)?;
        }
        pad(&mut table, 16);
    }

    let size = table.len();
    for (at, number) in [(4, size), (8, trailer), (0xC, 0), (0x24, items.len())] {
        set(&mut table, at, number);
    }
    table[0x2C] = width as u8;
    if let Some(behind) = behind {
        set(&mut table, 0x30, behind);
    }
    let places = items.iter().enumerate().map(|(file, item)| {
        let column = item.values.iter().map(|value| value.column).find(|&column| PLACES.contains(&old.columns[column].hash)).context("a file without a place")?;
        let number = numbers[file * columns + column].context("a file without a place")?;
        Ok((column, homes[column][number]))
    });
    let places = places.collect::<Result<_>>()?;
    Ok((table, places))
}

/// Adds the list of chunks and the chunks to `table`, which is only the header so far. Returns how many
/// bytes of them are behind the signature, if the table gets encrypted.
fn put_chunks(old: &Table, items: &[Item], table: &mut Vec<u8>) -> Result<Option<usize>> {
    let encrypted = old.header.cipher() != 0;
    let split = if encrypted { old.header.sealed()?[1].start } else { usize::MAX };
    // the key is only for encrypted tables
    let kept: Vec<_> = old.chunks.iter().filter(|chunk| encrypted || chunk.id != table::KEY_CHUNK).collect();
    table[0x1A..0x1C].copy_from_slice(&(kept.len() as u16).to_le_bytes());
    let mut chunks = Vec::new();
    let mut behind = None;
    for chunk in kept {
        if chunk.at.start >= split && behind.is_none() {
            pad(&mut chunks, 16);
            behind = Some(chunks.len());
        }
        ensure!(chunk.at.start >= split || behind.is_none(), "the chunks of the table are not in the order Nyxara knows");
        table.extend(chunk.id.to_le_bytes());
        table.extend(chunk.flag.to_le_bytes());
        table.extend((chunks.len() as u32).to_le_bytes());
        if chunk.id == table::TYPES_CHUNK {
            let types: std::collections::BTreeSet<u8> = items.iter().map(|item| item.spot.kind).collect();
            let start = chunks.len();
            chunks.push(types.len() as u8);
            chunks.extend(types);
            let len = (chunks.len() - start).next_multiple_of(8).max(chunk.at.len());
            chunks.resize(start + len, 0);
        } else {
            chunks.extend_from_slice(&old.bytes[chunk.at.clone()]);
        }
        pad(&mut chunks, 8);
    }
    pad(&mut chunks, 16);
    pad(table, 16);
    set(table, 0x1C, chunks.len());
    table.extend_from_slice(&chunks);
    Ok(encrypted.then(|| chunks.len() - behind.unwrap_or(chunks.len())))
}

/// Adds the lists that the values `rows` of a column lead to, and writes the distances into the values,
/// which stand at `homes`.
fn put_lists(old: &Table, kind: Option<Holds>, own: Option<&Lists>, rows: &[&Value], homes: &[usize], table: &mut Vec<u8>) -> Result<()> {
    let start = own.map_or(0, |lists| lists.at.start);
    if let Some(lists) = own {
        // copied as one piece, to a place that is as even as the old one
        table.resize(table.len() + (start + 16 - table.len() % 16) % 16, 0);
        table.extend_from_slice(&old.bytes[lists.at.clone()]);
    }
    let copied = table.len() - own.map_or(0, |lists| lists.at.len());
    for (value, &home) in rows.iter().zip(homes) {
        match &value.leads {
            Leads::Nowhere => {}
            Leads::Chunks(list) => {
                pad(table, 8);
                let distance = table.len() - home;
                set(table, home, distance);
                table.extend(list.iter().flat_map(|word| word.to_le_bytes()));
            }
            &Leads::List { list, from } => {
                let moved = |at: usize| at.checked_sub(start).map(|at| copied + at - home).context("a list outside its column's");
                let lead = if let Some(Holds::List(lead)) = kind { lead } else { 0 };
                set(table, home + lead, moved(list)?);
                if kind == Some(Holds::Blocks) {
                    for n in 0..value.bytes.u32_at(4)? as usize {
                        // distances of blocks count from the value as well
                        let block = from + old.bytes.u32_at(list + 12 * n + 4)? as usize;
                        set(table, home + moved(list)? + 12 * n + 4, moved(block)?);
                    }
                }
            }
        }
    }
    Ok(())
}

/// The hashes and type of a file called `name`. Its ending counts as a type if the game knows it, else as
/// part of the name.
pub fn naming(exe: &Exe, name: &str) -> (u64, Option<u8>, Option<u32>) {
    let name = name.to_ascii_lowercase().replace('\\', "/");
    let typed = name.rsplit_once('.').and_then(|(stem, ending)| Some((stem, (0..=u8::MAX).find(|&ty| exe.ext(ty) == Some(ending))?)));
    let (stem, ty) = typed.map_or((&name[..], None), |(stem, ty)| (stem, Some(ty)));
    (hash::name64(stem), ty, Some(hash::joaat(stem)))
}

/// Opens the archive that was just written to `path`.
pub fn read_back(exe: &Exe, path: &Path) -> Result<Archive> {
    Archive::open(exe, path).context("the new archive cannot be read")
}

/// Writes an archive with these columns (hash and width) and without files, to start from in tests.
#[doc(hidden)]
pub fn empty_archive(path: &Path, columns: &[(u64, u16)]) {
    std::fs::write(path, empty_table(columns, &[])).unwrap();
}

/// The table of such an archive, with `more` after its empty main part.
fn empty_table(columns: &[(u64, u16)], more: &[u8]) -> Vec<u8> {
    let mut table = vec![0; HEADER];
    table[..4].copy_from_slice(&nyxara_core::rpf::MAGIC);
    table[0x19] = nyxara_core::platform::XBOX_SERIES.letter;
    table[0x20..0x22].copy_from_slice(&(columns.len() as u16).to_le_bytes());
    table[0x2C..0x2E].copy_from_slice(&[1, 0xF]);
    for (hash, width) in columns {
        table.extend(hash.to_le_bytes());
        table.extend([0; 8]);
        table.extend(width.to_le_bytes());
        table.extend([0; 6]);
    }
    pad(&mut table, 16);
    table.extend_from_slice(more);
    pad(&mut table, 16);
    let size = table.len();
    set(&mut table, 4, size);
    set(&mut table, 8, size);
    table
}

#[cfg(test)]
mod tests {
    use nyxara_core::rpf::{Source, MAGIC};
    use nyxara_core::verify::placement;
    use nyxara_core::write::*;
    use std::sync::Arc;

    struct Held(Vec<u8>);

    impl Source for Held {
        fn bytes(&self, at: u64, count: usize) -> Result<Vec<u8>> {
            Ok(self.0.get(at as usize..at as usize + count).context("too short")?.to_vec())
        }
    }

    fn open(bytes: Vec<u8>) -> Result<Archive> {
        Archive::inside(&Exe::empty(), "made.rpf".into(), 0..bytes.len() as u64, Arc::new(Held(bytes)), Path::new(""))
    }

    /// An archive that is not encrypted: its columns with their widths and the values of its only file, or none; then
    /// what follows the values, and what follows the table.
    fn made(columns: &[(u64, u16, &[u8])], files: u8, lists: &[u8], contents: &[u8]) -> Archive {
        let mut table = vec![0; HEADER];
        table[..4].copy_from_slice(&MAGIC);
        (table[0x19], table[0x20], table[0x24], table[0x2C], table[0x2D]) = (b'z', columns.len() as u8, files, 1, 1);
        let mut from = 0u32;
        for (hash, width, value) in columns {
            table.extend(hash.to_le_bytes());
            table.extend([u32::from(files), from].map(u32::to_le_bytes).concat());
            table.extend([width.to_le_bytes(), [0; 2], [0; 2], [0; 2]].concat());
            from += value.len() as u32;
        }
        table.extend(vec![0; columns.len() * usize::from(files)]);
        pad(&mut table, 8);
        columns.iter().for_each(|column| table.extend(column.2));
        table.extend(lists);
        pad(&mut table, 16);
        let size = table.len();
        set(&mut table, 4, size);
        set(&mut table, 8, size);
        table.extend(contents);
        open(table).unwrap()
    }

    fn change(name: u64, kind: Option<u8>, bytes: &[u8]) -> Change {
        Change { kind, name, short: Some(name as u32), bytes: bytes.to_vec(), first: None, raw: false }
    }

    fn with(archive: &Archive, changes: &[Change]) -> Result<Archive> {
        let mut out = Vec::new();
        rebuild(&Exe::empty(), archive, changes.to_vec(), &mut out)?;
        open(out)
    }

    fn read(archive: &Archive, name: u64, kind: Option<u8>) -> Vec<u8> {
        let entry = archive.entries.iter().find(|entry| (entry.name, entry.kind) == (name, kind)).unwrap();
        archive.read(&Exe::empty(), entry).unwrap()
    }

    #[test]
    fn files_are_added_and_replaced() {
        let empty = made(&[(table::NAME, 8, &[]), (table::SHORT_HASH, 4, &[]), (table::PLACE, 24, &[]), (table::CHUNKS, 8, &[])], 0, &[], &[]);
        let text = b"some words that come back ".repeat(6000);
        let inner = [&MAGIC[..], &[7; 100]].concat();
        let first = with(&empty, &[change(5, None, &text), change(6, Some(0), &inner), change(5, Some(9), b"another kind")]).unwrap();
        assert_eq!((read(&first, 5, None), read(&first, 5, Some(9))), (text.clone(), b"another kind".to_vec()));
        // an archive lies there as it is, filled up to 16 bytes
        assert!(read(&first, 6, Some(0)).starts_with(&inner) && first.entries.iter().any(|entry| entry.kind == Some(0) && entry.chunks.is_empty()));
        let long = first.entries.iter().find(|entry| entry.size == text.len() as u64).unwrap();
        assert!(long.chunks.len() == 3 && long.stored < long.size && long.short == Some(5));

        let raw = Change { raw: true, ..change(5, Some(9), &text) };
        let second = with(&first, &[raw, change(8, None, b"new")]).unwrap();
        assert_eq!(second.entries.len(), 4);
        assert_eq!([read(&second, 5, None), read(&second, 5, Some(9)), read(&second, 8, None)], [text.clone(), text, b"new".to_vec()]);
        assert!(second.entries.iter().all(|entry| entry.at % 16 == 0 && entry.at >= second.header.size() as u64));
        // of several changes to one file the last one counts, and without any it is all as before
        let third = with(&second, &[change(8, None, b"old"), change(8, None, b"newest")]).unwrap();
        assert_eq!((read(&third, 8, None), third.entries.len()), (b"newest".to_vec(), 4));
        let same = with(&third, &[]).unwrap();
        let contents = |archive: &Archive| archive.entries.iter().map(|entry| (entry.name, entry.kind, archive.read(&Exe::empty(), entry).unwrap())).collect::<Vec<_>>();
        assert!(contents(&same) == contents(&third) && check(&Exe::empty(), &same, Vec::new()).is_ok());
    }

    /// The game finds the second block of a resource by the length of the first.
    #[test]
    fn resources_keep_their_blocks() {
        let resource = |first: u32, second: u32| {
            let pieces = [first, second].into_iter().filter(|size| *size > 0).map(|size| Chunk { stored: size, zeros: 0, unpacked: size, method: Chunk::AS_IS });
            let words: Vec<u64> = pieces.scan(0, |at, piece| { let word = piece.to_word(2, *at); *at += u64::from(piece.stored); word.ok() }).collect();
            let place = |at: u32| [&[first, second, (first + second) / 16 + 1, at / 16].map(u32::to_le_bytes).concat()[..], &[3, 0, 0, 0, 0, 0, 0, 0]].concat();
            let list = [&8u32.to_le_bytes()[..], &(words.len() as u16).to_le_bytes(), &[8, 2]].concat();
            let lists = words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>();
            let archive = |at: u32| made(&[(table::NAME, 8, &5u64.to_le_bytes()), (table::RESOURCE_PLACE, 20, &place(at)), (table::CHUNKS, 8, &list)], 1, &lists, &[vec![0; 16], vec![1; first as usize], vec![2; second as usize]].concat());
            let at = archive(0).header.size();
            archive(at as u32)
        };
        let two = resource(0x1_2340, 0x230);
        let old = read(&two, 5, Some(3));
        assert!((old.len(), old[0x1_233F], old[0x1_2340]) == (0x1_2570, 1, 2));
        let kind = Some(3);
        let new: Vec<u8> = (0..old.len()).map(|at| (at / 7) as u8).collect();
        let again = with(&two, &[change(5, kind, &new)]).unwrap();
        assert!(read(&again, 5, kind) == new && again.entries[0].first == 0x1_2340 && placement(&again.entries[0]).is_none());
        // 64 KiB, what is left of the first block, and the second one
        assert_eq!(again.entries[0].chunks.iter().map(|chunk| chunk.unpacked).collect::<Vec<_>>(), [0x1_0000, 0x2340, 0x230]);
        // of another length only if it is said which block that is
        let longer = [&new[..], &[0; 32]].concat();
        assert!(with(&two, &[change(5, kind, &longer)]).is_err());
        let told = with(&two, &[Change { first: Some(0x1_2360), ..change(5, kind, &longer) }]).unwrap();
        assert!(told.entries[0].first == 0x1_2360 && read(&told, 5, kind) == longer);
        assert!(with(&two, &[Change { first: Some(0x1_2370), ..change(5, kind, &longer) }]).is_err());
        // with one block there is no doubt
        let one = resource(0x100, 0);
        assert_eq!(with(&one, &[change(5, kind, &[7; 0x340])]).unwrap().entries[0].first, 0x340);
        assert!(with(&one, &[change(5, kind, &[7; 0x341])]).is_err() && with(&one, &[change(6, kind, &[7; 0x340])]).is_err());
    }

    /// Small archives of the game with a new first file: that one is another, all others are the same.
    #[test]
    #[ignore = "needs NYXARA_GAME_DIR"]
    fn archives_of_the_game_are_written_anew() {
        let Some(folder) = std::env::var_os("NYXARA_GAME_DIR") else { return };
        let exe = Exe::load(&Path::new(&folder).join("game_scarlett_master.exe")).unwrap();
        let mut count = 0;
        let outer = Archive::open(&exe, &Path::new(&folder).join("data.rpf")).unwrap();
        for entry in outer.entries.iter().filter(|entry| outer.is_archive(entry) && entry.stored < 40 << 20) {
            let archive = outer.nested(&exe, entry, "inner").unwrap();
            let Some(target) = archive.entries.iter().find(|entry| entry.kind != Some(0)) else { continue };
            let mut bytes = archive.read(&exe, target).unwrap();
            bytes.reverse();
            let change = Change { kind: target.kind, name: target.name, short: target.short, bytes: bytes.clone(), first: None, raw: false };
            let mut out = Vec::new();
            rebuild(&exe, &archive, vec![change], &mut out).unwrap();
            let new = Archive::inside(&exe, "new".into(), 0..out.len() as u64, Arc::new(Held(out)), Path::new("")).unwrap();
            assert_eq!(new.entries.len(), archive.entries.len());
            for (new_entry, old) in new.entries.iter().zip(&archive.entries) {
                assert_eq!((new_entry.name, new_entry.kind, new_entry.size, new_entry.first), (old.name, old.kind, old.size, old.first));
                let same = if std::ptr::eq(old, target) { new.read(&exe, new_entry).unwrap() == bytes } else { new.read_raw(new_entry).unwrap() == archive.read_raw(old).unwrap() };
                assert!(same, "{:016x}", old.name);
            }
            count += 1;
        }
        println!("{count} archives written anew");
        assert!(count > 0);
    }
}
