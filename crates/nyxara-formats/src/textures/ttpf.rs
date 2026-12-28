//! Texture stores (`.ttpf`): the large files beside the archives with the textures that the game loads page by page. A
//! mod can replace their textures and add new ones.
//!
//! A store starts with four letters, the length of its table and the end of its pages (40 bits). The table has 64 bits
//! for each chunk of the file (`Chunk`), in the order of the pages. The word before the first chunk says where the index
//! is, the one behind the last chunk where the file ends. The index (`ETPF`) has the number of textures, 16 bytes about
//! each (`Entry`), and then the hashes of their names, in order, since the game searches them.
//!
//! What the game cannot do without:
//! - a texture starts with a chunk and ends with one;
//! - a chunk is loaded with all its bytes, and what follows them up to the next one is counted in its word;
//! - places in the file have 32 bits, pages of textures 21, and the number of textures 16.

use bcpack::bc1::{QuadTable, Window};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use nyxara_core::error::{anyhow, bail, ensure, Context, Result};
use nyxara_core::platform::{Platform, PLATFORMS};
use nyxara_formats::convert::NotRead;
use nyxara_formats::picture::Picture;
use nyxara_formats::texture::{Given, Layout, Sort, Texture};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const PAGE: u64 = 0x1000;
/// Where the table starts.
const TABLE: usize = 0x10;
/// The first 16 bytes of the index, and as many are about each texture.
const ABOUT: usize = 16;
/// The game can load a texture from this many pages.
const PAGES: u64 = 1 << 21;
const MOST_TEXTURES: usize = 0xFFFF;

const STORED: u64 = 0;
const ZLIB: u64 = 8;

/// From the lowest bit: 24 bits for its place in the file in steps of 256, 2 without use, 4 for how it is packed, 22 for
/// its first page, 12 for the number of zeros behind it.
#[derive(Clone, Copy)]
struct Chunk(u64);

impl Chunk {
    fn new(place: u64, start: u64, codec: u64, zeros: u64) -> Chunk {
        Chunk(place >> 8 | codec << 26 | (start / PAGE) << 30 | zeros << 52)
    }
    fn place(self) -> u64 {
        (self.0 & 0xFF_FFFF) << 8
    }
    fn codec(self) -> u64 {
        self.0 >> 26 & 15
    }
    /// The address that its first page stands for.
    fn start(self) -> u64 {
        (self.0 >> 30 & 0x3F_FFFF) * PAGE
    }
    fn zeros(self) -> usize {
        (self.0 >> 52) as usize
    }
    fn moved(self, place: u64) -> Chunk {
        Chunk(self.0 & !0xFF_FFFF | place >> 8)
    }
}

/// A texture of a store.
#[derive(Clone)]
pub struct Entry {
    pub hash: u64,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    /// How many pictures of this size. A cube has six.
    pub pictures: u32,
    /// Its format's number.
    pub dxgi: u32,
    /// How its tiles are laid out. For cubes it says which chunk has all their levels: those before have the smaller ones
    /// only, to be loaded first.
    tiles: u32,
    start: u64,
    /// All that the index has about it.
    about: [u32; 4],
}

impl Entry {
    fn read(platform: &Platform, about: [u32; 4], hash: u64) -> Entry {
        let [size, form, page, _] = about;
        let bits = |word: u32, from: u32, count: u32| word >> from & ((1 << count) - 1);
        Entry {
            hash,
            width: bits(size, 0, 14) + 1,
            height: bits(size, 14, 14) + 1,
            levels: (platform.store_levels)(size, form),
            pictures: bits(form, 10, 11) + 1,
            dxgi: bits(form, 3, 7),
            tiles: bits(form, 24, 4),
            start: u64::from(bits(page, 0, 21)) * PAGE,
            about,
        }
    }

    fn is_cube(&self) -> bool {
        (9..=12).contains(&self.tiles)
    }

    /// The bytes about it, with another first page.
    fn about(&self, start: u64) -> impl Iterator<Item = u8> {
        let mut about = self.about;
        about[2] = about[2] & !(PAGES as u32 - 1) | (start / PAGE) as u32;
        about.into_iter().flat_map(u32::to_le_bytes)
    }
}

/// The hash that a file's name without its ending stands for: 16 digits are the hash itself.
fn hash_of(stem: &str) -> u64 {
    match u64::from_str_radix(stem, 16) {
        Ok(hash) if stem.len() == 16 => hash,
        _ => nyxara_core::hash::name64(stem),
    }
}

fn read_part(file: &mut File, place: u64, length: usize) -> Result<Vec<u8>> {
    let mut part = vec![0; length];
    file.seek(SeekFrom::Start(place))?;
    file.read_exact(&mut part).with_context(|| format!("the file ends before 0x{place:X} + {length}"))?;
    Ok(part)
}

pub struct Store {
    pub path: PathBuf,
    /// In the order of their hashes.
    pub textures: Vec<Entry>,
    platform: &'static Platform,
    /// The word before the first chunk.
    index: u64,
    /// The last one is no chunk but the end.
    chunks: Vec<Chunk>,
}

impl Store {
    /// Reads the table and the index, not the textures.
    pub fn open(path: &Path) -> Result<Store> {
        let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let length = file.metadata()?.len();
        let known = || PLATFORMS.map(|platform| format!("{} for {}", platform.store_start.escape_ascii(), platform.name)).join(", ");
        let head = read_part(&mut file, 0, TABLE).ok();
        let platform = head.as_ref().and_then(|head| PLATFORMS.into_iter().find(|platform| head.starts_with(platform.store_start)));
        let (Some(head), Some(platform)) = (head, platform) else { bail!("this is no texture store: it does not start with {}", known()) };
        ensure!(length <= u32::MAX as u64, "a store of {length} bytes is more than the game can read");

        let count = nyxara_core::resource::value::<u32>(&head, 4).unwrap_or(0) as usize;
        ensure!((3..1 << 24).contains(&count), "a store cannot have a table of {count} words");
        let table = read_part(&mut file, TABLE as u64, 8 * count).context("the table")?;
        let mut words = nyxara_core::resource::values::<u64>(&table);
        let index = words.next().unwrap_or(0);
        let chunks: Vec<Chunk> = words.map(Chunk).collect();
        for (number, pair) in chunks.windows(2).enumerate() {
            let [chunk, next] = [pair[0], pair[1]];
            ensure!(chunk.start() < next.start(), "chunk {number} has no pages");
            ensure!(chunk.place() + (chunk.zeros() as u64) < next.place(), "chunk {number} has no bytes");
            ensure!(chunk.codec() <= ZLIB, "chunk {number} is packed in way {}, which is not known", chunk.codec());
        }
        let end = chunks[chunks.len() - 1].place();
        ensure!(end == length, "the store should end at {end}, and has {length} bytes");
        ensure!(chunks[0].place() >= (TABLE + table.len()) as u64, "the first chunk is in the table");

        let place = (index & 0xFFFF_FFFF) << 8;
        let head = read_part(&mut file, place, ABOUT).context("the index")?;
        ensure!(head.starts_with(b"ETPF") && head[5] & 2 != 0, "there is no index at 0x{place:X}");
        let count = nyxara_core::resource::value::<u32>(&head, 8).unwrap_or(0) as usize;
        ensure!(place + (ABOUT + count * (ABOUT + 8)) as u64 <= chunks[0].place(), "an index of {count} textures would go into the first chunk");
        let list = read_part(&mut file, place + ABOUT as u64, count * (ABOUT + 8)).context("the index")?;
        let (abouts, hashes) = list.split_at(count * ABOUT);
        let textures = nyxara_core::resource::values(abouts).zip(nyxara_core::resource::values(hashes)).map(|(about, hash)| Entry::read(platform.in_stores, about, hash)).collect();
        Ok(Store { path: path.to_path_buf(), textures, platform: platform.in_stores, index, chunks })
    }

    /// The texture with this name, or this hash as 16 digits.
    pub fn find(&self, stem: &str) -> Option<&Entry> {
        let hash = hash_of(stem);
        self.textures.iter().find(|texture| texture.hash == hash)
    }

    /// The texture without its pixels.
    fn blank(&self, entry: &Entry) -> Texture {
        let (sort, tiles) = if entry.is_cube() { (Sort::Cube, 1) } else { (Sort::Flat, entry.tiles as u8) };
        Texture {
            name: format!("{:016x}", entry.hash), width: entry.width, height: entry.height, depth: entry.pictures, sort, levels: entry.levels,
            format: (self.platform.picture)(entry.dxgi as u8), tiles, platform: self.platform, data: Vec::new(), at: 0,
        }
    }

    /// The chunk that starts here. For the end of the pages it is the one that is none.
    fn chunk(&self, start: u64) -> Option<usize> {
        self.chunks.binary_search_by_key(&start, |chunk| chunk.start()).ok()
    }

    /// The chunks with an entry's pixels.
    fn chunks_of(&self, entry: &Entry, layout: &Layout) -> Result<Range<usize>> {
        let mut from = self.chunk(entry.start).context("it does not start with a chunk")?;
        let length = layout.total * u64::from(entry.pictures);
        if entry.is_cube() {
            ensure!(entry.width == entry.height && entry.pictures % 6 == 0, "{} pictures of {} x {} are no cube", entry.pictures, entry.width, entry.height);
            from += entry.tiles as usize - 9;
            let start = self.chunks.get(from).context("its last chunk is missing")?.start();
            let to = self.chunks.partition_point(|chunk| chunk.start() < start + length);
            ensure!(to < self.chunks.len(), "it goes on behind the end of the store");
            return Ok(from..to);
        }
        match self.chunk(entry.start + length) {
            Some(to) => Ok(from..to),
            None if entry.pictures > 1 => Err(nyxara_core::error::Error::new(NotRead("store arrays laid out otherwise")).context(format!("{} pictures that take more than their tiles", entry.pictures))),
            None => bail!("it does not end with a chunk"),
        }
    }

    /// Where an entry starts in the file, and how many bytes it has there.
    pub fn place(&self, entry: &Entry) -> Result<(u64, u64)> {
        let chunks = self.chunks_of(entry, &self.blank(entry).layout()?)?;
        let [from, to] = [chunks.start, chunks.end].map(|chunk| self.chunks[chunk].place());
        Ok((from, to - from))
    }

    /// The pages of a chunk.
    fn unpack_chunk(&self, file: &mut File, number: usize, dxgi: u32) -> Result<Vec<u8>> {
        static TABLES: LazyLock<(Window, QuadTable)> = LazyLock::new(|| (Window::default_table(), QuadTable::default_table()));
        let (chunk, next) = (self.chunks[number], self.chunks[number + 1]);
        let mut stored = read_part(file, chunk.place(), (next.place() - chunk.place()) as usize)?;
        let length = (next.start() - chunk.start()) as usize;
        let all = match chunk.codec() {
            STORED => { stored.truncate(length); stored }
            ZLIB => {
                let mut all = Vec::with_capacity(length);
                ZlibDecoder::new(&stored[..stored.len() - chunk.zeros()]).take(length as u64).read_to_end(&mut all).with_context(|| format!("chunk {number}"))?;
                all
            }
            codec => {
                let mode = bcpack::pixels::mode_from_dxgi(dxgi).map(|(mode, _)| mode).filter(|mode| u64::from(mode.codec() >> 2) == codec);
                let mode = mode.with_context(|| format!("chunk {number} is packed for another format than its texture has"))?;
                let blocks = bcpack::decode_chunk(mode, &stored, length / mode.block_bytes(), &TABLES.0, &TABLES.1);
                blocks.map_err(|error| anyhow!("chunk {number}: {error}"))?.blocks
            }
        };
        ensure!(all.len() == length, "chunk {number} has not the {length} bytes that it should");
        Ok(all)
    }

    fn unpack(&self, chunks: Range<usize>, dxgi: u32) -> Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        let mut all = Vec::new();
        for number in chunks {
            all.extend(self.unpack_chunk(&mut file, number, dxgi)?);
        }
        Ok(all)
    }

    /// The entry with as many levels as it has room for in the store. A picture starts with a chunk and ends with one, so if it does
    /// not with the number of levels that the index says, the nearest number that it does with is the right one.
    pub fn mended(&self, entry: &Entry) -> Entry {
        let fits = |entry: &Entry| self.blank(entry).layout().and_then(|layout| self.chunks_of(entry, &layout)).is_ok();
        if entry.pictures != 1 || entry.is_cube() || self.blank(entry).tiling().is_err() || fits(entry) {
            return entry.clone();
        }
        let mut others: Vec<u32> = (1..=entry.width.max(entry.height).ilog2() + 1).filter(|&levels| levels != entry.levels).collect();
        others.sort_by_key(|levels| levels.abs_diff(entry.levels));
        others.into_iter().map(|levels| Entry { levels, ..entry.clone() }).find(fits).unwrap_or_else(|| entry.clone())
    }

    /// The largest level that can be read, as a picture to look at, and its number: 0 is the whole picture. If a chunk cannot be
    /// unpacked, only the levels in it are lost, and a smaller one is still there.
    pub fn shown(&self, entry: &Entry) -> Result<(Picture, u32)> {
        let entry = &self.mended(entry);
        let whole = self.read(entry).and_then(|texture| nyxara_formats::texture::shown(entry.dxgi, entry.width, entry.height, texture.first_level()?));
        let why = match whole {
            Ok(picture) => return Ok((picture, 0)),
            Err(why) if entry.pictures != 1 => return Err(why),
            Err(why) => why,
        };
        let layout = self.blank(entry).layout()?;
        let (mut file, mut data, mut good) = (File::open(&self.path)?, Vec::new(), Vec::<Range<usize>>::new());
        for number in self.chunks_of(entry, &layout)? {
            let (from, length) = (data.len(), (self.chunks[number + 1].start() - self.chunks[number].start()) as usize);
            match self.unpack_chunk(&mut file, number, entry.dxgi) {
                Ok(pages) => {
                    data.extend(pages);
                    match good.last_mut() {
                        Some(last) if last.end == from => last.end = data.len(),
                        _ => good.push(from..data.len()),
                    }
                }
                Err(_) => data.resize(from + length, 0),
            }
        }
        let Some((level, rows)) = layout.largest(&data, &good) else { return Err(why) };
        let level = level as u32;
        Ok((nyxara_formats::texture::shown(entry.dxgi, (entry.width >> level).max(1), (entry.height >> level).max(1), rows)?, level))
    }

    /// How many chunks are packed in each way: not at all, zlib, for blocks.
    pub fn ways(&self) -> [usize; 3] {
        let mut ways = [0; 3];
        for chunk in &self.chunks[..self.chunks.len() - 1] {
            ways[match chunk.codec() { STORED => 0, ZLIB => 1, _ => 2 }] += 1;
        }
        ways
    }

    /// The texture with all its pixels.
    pub fn read(&self, entry: &Entry) -> Result<Texture> {
        let entry = &self.mended(entry);
        let blank = self.blank(entry);
        let layout = blank.layout()?;
        let mut data = self.unpack(self.chunks_of(entry, &layout)?, entry.dxgi)?;
        let (pictures, total) = (entry.pictures as usize, layout.total as usize);
        if entry.is_cube() {
            data.truncate(total * pictures);
        } else if pictures > 1 {
            // Here a level has all pictures before the next level starts. In a dictionary, and in `Texture`, a picture
            // has all its levels first. Levels that share a tile are copied together.
            let mut sorted = vec![0; data.len()];
            for (number, picture) in sorted.chunks_exact_mut(total).enumerate() {
                for level in &layout.levels {
                    let (from, length) = (level.at as usize, level.bytes as usize);
                    picture[from..from + length].copy_from_slice(&data[from * pictures + length * number..][..length]);
                }
            }
            data = sorted;
        }
        Ok(Texture { data, ..blank })
    }

    /// Whether the entry is a single picture that can be read, and so replaced.
    fn is_plain(&self, entry: &Entry) -> bool {
        entry.pictures == 1 && self.blank(entry).tiling().is_ok()
    }

    /// The texture that a new one of this size is made like: of the best format there is, and like most of these.
    fn model(&self, size: (u32, u32)) -> Option<&Entry> {
        let form = |entry: &Entry| (entry.dxgi, entry.tiles, entry.levels);
        let fitting: Vec<&Entry> = self.textures.iter().filter(|entry| (entry.width, entry.height) == size && self.is_plain(entry)).collect();
        let mut count = HashMap::new();
        fitting.iter().for_each(|entry| *count.entry(form(entry)).or_insert(0) += 1);
        // BC7 and BC3, with colours as screens have them first
        let quality = |entry: &Entry| [99, 98, 78, 77].iter().position(|best| *best == entry.dxgi).unwrap_or(4);
        fitting.into_iter().min_by_key(|entry| (quality(entry), Reverse(count[&form(entry)])))
    }

    /// Some stores share their textures by the lowest bits of the hashes. The name of such a one ends with its number and
    /// the bits, `_1_3`. This gives the name of the store that a texture belongs in, if that is another one.
    fn sibling(&self, hash: u64) -> Option<String> {
        let stem = self.path.file_stem()?.to_str()?;
        let (rest, bits) = stem.rsplit_once('_')?;
        let (base, number) = rest.rsplit_once('_')?;
        let (number, mask): (u64, u64) = (number.parse().ok()?, bits.parse().ok()?);
        let shares = mask < u64::MAX && (mask + 1).is_power_of_two() && number <= mask;
        (shares && hash & mask != number).then(|| format!("{base}_{}_{mask}.ttpf", hash & mask))
    }
}

/// What a file changes in a store.
pub struct Edit {
    hash: u64,
    goes: Goes,
    /// Packed with zlib.
    chunks: Vec<Vec<u8>>,
    /// The elements of its largest level.
    level: Vec<u8>,
}

enum Goes {
    /// In place of these chunks.
    Over(Range<usize>),
    /// Behind all others, as a texture like this one, with so many pages for each chunk. If the store has a texture with
    /// its name, that is no longer listed.
    Behind(Entry, Vec<u64>),
}

/// What these files change, each with its name in the store, and what is wrong with them. If several are for the same
/// texture, the last one counts. A file with the picture that is there already changes nothing.
pub fn edits(store: &Store, files: &[(String, PathBuf)]) -> (Vec<Edit>, Vec<String>) {
    let mut errors = Vec::new();
    let mut by_texture: BTreeMap<u64, Vec<&(String, PathBuf)>> = BTreeMap::new();
    let mut order = Vec::new();
    for file in files {
        match Given::stem(&file.0) {
            Some(stem) => {
                let files = by_texture.entry(hash_of(stem)).or_default();
                if files.is_empty() {
                    order.push(hash_of(stem));
                }
                files.push(file);
            }
            None => errors.push(format!("{}: textures are replaced by PNG and DDS files", file.0)),
        }
    }
    let mut edits = Vec::new();
    for hash in order {
        let files = &by_texture[&hash];
        let Some((name, path)) = files.last() else { continue };
        let twice = files.iter().enumerate().find_map(|(number, file)| files[..number].iter().find(|other| other.1.parent() == file.1.parent()).map(|other| [&other.1, &file.1]));
        let made = match twice {
            Some([one, other]) => Err(anyhow!("a folder can have only one file for a texture, and there are two for {hash:016x}: {} and {}", one.display(), other.display())),
            None => edit(store, hash, path),
        };
        match made {
            Ok(edit) => edits.extend(edit),
            Err(error) => errors.push(format!("{name}: {error:#}")),
        }
    }
    (edits, errors)
}

fn edit(store: &Store, hash: u64, path: &Path) -> Result<Option<Edit>> {
    let old = store.textures.iter().find(|entry| entry.hash == hash);
    let like = |size: (u32, u32)| {
        store.model(size).with_context(|| format!("a texture of {} x {} is made like another one of that size, and {} has none", size.0, size.1, store.path.display()))
    };
    let (given, entry, new) = match old {
        Some(old) => {
            let given = Given::open(path)?;
            let size = given.size()?;
            let same = size == (old.width, old.height);
            let entry = if same { old } else { like(size).with_context(|| format!("{hash:016x} has {} x {} pixels, and the file {} x {}", old.width, old.height, size.0, size.1))? };
            (given, entry, !same)
        }
        None => {
            if let Some(sibling) = store.sibling(hash) {
                bail!("the texture {hash:016x} belongs in {sibling}");
            }
            let given = Given::open(path)?;
            ensure!(matches!(given, Given::Png(_)), "there is no texture {hash:016x} in {}, and a new one is made from a PNG file only", store.path.display());
            let entry = like(given.size()?).with_context(|| format!("there is no texture {hash:016x} in the store"))?;
            (given, entry, true)
        }
    };
    ensure!(entry.pictures == 1, "{hash:016x} has {} pictures, and only textures with one can be replaced", entry.pictures);
    let mut texture = store.read(entry)?;
    let mut data = texture.data.clone();
    if !given.put(&texture, &mut data)? && !new {
        return Ok(None);
    }
    texture.data = data;
    let numbers = store.chunks_of(entry, &texture.layout()?)?;
    let lengths: Vec<u64> = store.chunks[numbers.start..=numbers.end].windows(2).map(|pair| pair[1].start() - pair[0].start()).collect();
    let mut rest = &texture.data[..];
    let chunks = lengths.iter().map(|length| {
        let (part, after) = rest.split_at(*length as usize);
        rest = after;
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::best());
        packed.write_all(part)?;
        Ok(packed.finish()?)
    }).collect::<Result<_>>()?;
    let goes = if new { Goes::Behind(entry.clone(), lengths) } else { Goes::Over(numbers) };
    Ok(Some(Edit { hash, goes, chunks, level: texture.first_level()? }))
}

/// What a changed store consists of behind its head.
enum Part<'a> {
    /// Bytes of the old one.
    Old(Range<u64>),
    /// A new chunk, and the zeros behind it.
    New(&'a [u8], u64),
}

/// The store with these changes. All chunks that these do not touch stay as they are, and in the same place of a page of
/// the file.
pub fn write(store: &Store, edits: &[Edit], out: &mut dyn Write) -> Result<()> {
    let mut file = File::open(&store.path)?;
    let (chunks, end) = store.chunks.split_at(store.chunks.len() - 1);
    let end = end[0];
    let mut head = read_part(&mut file, 0, chunks[0].place() as usize)?;
    let behind = || edits.iter().filter_map(|edit| match &edit.goes {
        Goes::Behind(entry, lengths) => Some((edit, entry, lengths)),
        Goes::Over(_) => None,
    });
    let words = 2 + chunks.len() + behind().map(|(edit, ..)| edit.chunks.len()).sum::<usize>();
    let grows = words > store.chunks.len() + 1;
    let mut index = store.index;
    if grows {
        let place;
        (head, place) = with_new_entries(store, &head, words, behind().map(|(edit, entry, lengths)| (edit.hash, entry, lengths.iter().sum())))?;
        index = index & !0xFFFF_FFFF | place >> 8;
    }

    let mut place = head.len() as u64;
    let mut table = Vec::with_capacity(words);
    let mut parts = Vec::new();
    let mut number = 0;
    while number < chunks.len() {
        let over = edits.iter().find_map(|edit| match &edit.goes {
            Goes::Over(chunks) if chunks.start == number => Some(edit),
            _ => None,
        });
        let Some(edit) = over else {
            let (from, to) = (chunks[number].place(), store.chunks[number + 1].place());
            table.push(chunks[number].moved(place));
            parts.push(Part::Old(from..to));
            place += to - from;
            number += 1;
            continue;
        };
        for bytes in &edit.chunks {
            let end = place + bytes.len() as u64;
            let zeros = store.chunks[number + 1].place().wrapping_sub(end) % PAGE;
            table.push(Chunk::new(place, chunks[number].start(), ZLIB, zeros));
            parts.push(Part::New(bytes, zeros));
            place = end + zeros;
            number += 1;
        }
    }
    let mut start = end.start();
    for (edit, _, lengths) in behind() {
        for (bytes, length) in edit.chunks.iter().zip(lengths) {
            let zeros = (bytes.len() as u64).next_multiple_of(256) - bytes.len() as u64;
            table.push(Chunk::new(place, start, ZLIB, zeros));
            parts.push(Part::New(bytes, zeros));
            place += bytes.len() as u64 + zeros;
            start += length;
        }
    }
    ensure!(place <= u32::MAX as u64, "the store would have {place} bytes, which is more than the game can read");
    ensure!(start / PAGE < PAGES, "the store would have more pages than the game can read");
    // of the end, the bits that are no place and no page stay
    let last = Chunk::new(place, start, 0, 0).0;
    table.push(Chunk(end.0 & !Chunk::new(0xFFFF_FF00, 0x3F_FFFF * PAGE, 0, 0).0 | last));

    if grows {
        head[4..8].copy_from_slice(&(words as u32).to_le_bytes());
        // the end of the pages has 40 bits
        head[8..13].copy_from_slice(&start.to_le_bytes()[..5]);
    }
    let table = [index].into_iter().chain(table.iter().map(|chunk| chunk.0));
    for (place, word) in head[TABLE..].chunks_exact_mut(8).zip(table) {
        place.copy_from_slice(&word.to_le_bytes());
    }
    out.write_all(&head)?;
    for part in parts {
        match part {
            Part::Old(range) => {
                file.seek(SeekFrom::Start(range.start))?;
                let length = range.end - range.start;
                ensure!(std::io::copy(&mut (&mut file).take(length), out)? == length, "{} got shorter", store.path.display());
            }
            Part::New(bytes, zeros) => {
                out.write_all(bytes)?;
                std::io::copy(&mut std::io::repeat(0).take(zeros), out)?;
            }
        }
    }
    Ok(())
}

/// All before the first chunk, with room for a table of so many words and with new textures in the index, and where the
/// index is. A new texture has the hash of its name, one it is like, and the length of its pages.
fn with_new_entries<'a>(store: &Store, head: &[u8], words: usize, new: impl Iterator<Item = (u64, &'a Entry, u64)>) -> Result<(Vec<u8>, u64)> {
    let old = ((store.index & 0xFFFF_FFFF) << 8) as usize;
    let mut entries: BTreeMap<u64, (&Entry, u64)> = store.textures.iter().map(|entry| (entry.hash, (entry, entry.start))).collect();
    let mut start = store.chunks[store.chunks.len() - 1].start();
    for (hash, like, length) in new {
        entries.insert(hash, (like, start));
        start += length;
    }
    ensure!(entries.len() <= MOST_TEXTURES, "a store can have {MOST_TEXTURES} textures at most");

    let mut all = head[..TABLE].to_vec();
    // the game reads 16 bytes more than the table has
    let place = (TABLE + 8 * words + 16).next_multiple_of(256);
    all.resize(place, 0);
    all.extend_from_slice(&head[old..old + ABOUT]);
    all[place + 8..place + 12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    all.extend(entries.values().flat_map(|(entry, start)| entry.about(*start)));
    all.extend(entries.keys().flat_map(|hash| hash.to_le_bytes()));
    // what else there is, as it is
    all.extend_from_slice(&head[old + ABOUT + store.textures.len() * (ABOUT + 8)..]);
    // whole pages more, so that all chunks move by these
    let more = (all.len().saturating_sub(head.len())).next_multiple_of(PAGE as usize);
    all.resize(head.len() + more, 0);
    Ok((all, place as u64))
}

/// Reads a store that was just written, and compares each changed texture with what it should be.
pub fn read_back(path: &Path, edits: &[Edit]) -> Result<()> {
    let store = Store::open(path)?;
    for edit in edits {
        let entry = store.textures.iter().find(|entry| entry.hash == edit.hash).with_context(|| format!("the texture {:016x} is not there", edit.hash))?;
        ensure!(store.read(entry)?.first_level()? == edit.level, "the texture {:016x} is not what was written", edit.hash);
    }
    Ok(())
}

/// What is wrong with a store: its table, or a texture that should be readable but does not lie in whole chunks.
pub fn verify(path: &Path) -> Result<Vec<String>> {
    let store = Store::open(path)?;
    let wrong = |entry: &Entry| {
        let texture = store.blank(entry);
        let error = texture.layout().and_then(|layout| store.chunks_of(entry, &layout)).err()?;
        Some(format!("{} ({} x {}, {} levels, {}): {error:#}", texture.name, entry.width, entry.height, entry.levels, nyxara_formats::texture::format_name(entry.dxgi)))
    };
    Ok(store.textures.iter().filter(|entry| store.is_plain(entry)).filter_map(wrong).collect())
}

/// The store that a mod's file is for, and its name in there.
pub fn split(path: &str) -> Option<(&str, &str)> {
    path.rsplit_once('/').filter(|(store, _)| store.to_ascii_lowercase().ends_with(".ttpf"))
}

#[cfg(test)]
mod tests {
    use nyxara_core::platform::XBOX_SERIES;
    use nyxara_core::testing::Folder;
    use nyxara_formats::picture::Pixel;
    use nyxara_formats::picture::tests::Drawn as _;
    use nyxara_formats::textures::ttpf::*;
    use nyxara_formats::{dds, texture};

    const PINK: [u8; 4] = [255, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];

    /// The texture that `pixel` gives the pixels of.
    fn made(side: u32, tiles: u8, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let format = (XBOX_SERIES.picture)(71);
        let mut texture = Texture { name: String::new(), width: side, height: side, depth: 1, sort: Sort::Flat, levels: 1, format, tiles, platform: XBOX_SERIES.in_stores, data: Vec::new(), at: 0 };
        texture.data = vec![0; texture.layout().unwrap().total as usize];
        let bytes = (0..side * side).flat_map(|number| pixel(number % side, number / side)).collect();
        let mut data = texture.data.clone();
        texture.replace(&mut data, &Picture { width: side, height: side, pixel: Pixel::Rgba8, bytes }).unwrap();
        data
    }

    /// Four words about a texture in BC1 with a level that stays or one that is loaded later.
    fn about(side: u32, pictures: u32, tiles: u32, start: u64, stays: bool) -> [u32; 4] {
        [side - 1 | side - 1 << 14 | u32::from(!stays) << 28, u32::from(stays) | 71 << 3 | pictures - 1 << 10 | 1 << 21 | tiles << 24, (start / PAGE) as u32, 0]
    }

    /// A store with these chunks (their pages' data, and whether they are packed) and textures, numbered from 1.
    fn store(chunks: &[(Vec<u8>, bool)], textures: &[[u32; 4]]) -> Vec<u8> {
        let mut file = b"RDS5".to_vec();
        let words = chunks.len() + 2;
        let place = (TABLE + 8 * words).next_multiple_of(256);
        file.resize(place, 0);
        file.extend(b"ETPF\0\x02\0\0");
        file.extend((textures.len() as u64).to_le_bytes());
        file.extend(textures.iter().flatten().flat_map(|word| word.to_le_bytes()));
        file.extend((1..=textures.len() as u64).flat_map(u64::to_le_bytes));
        file.resize(file.len().next_multiple_of(256), 0);
        let (mut table, mut start) = (vec![place as u64 >> 8], PAGE);
        for (data, packs) in chunks {
            let place = file.len() as u64;
            if *packs {
                let mut packed = ZlibEncoder::new(&mut file, Compression::fast());
                packed.write_all(data).unwrap();
                packed.finish().unwrap();
            } else {
                file.extend(data);
            }
            let end = file.len();
            file.resize(end.next_multiple_of(256), 0);
            table.push(Chunk::new(place, start, if *packs { ZLIB } else { STORED }, (file.len() - end) as u64).0);
            start += data.len() as u64;
        }
        table.push(Chunk::new(file.len() as u64, start, 1, 0).0);
        file[4..8].copy_from_slice(&(words as u32).to_le_bytes());
        file[8..16].copy_from_slice(&start.to_le_bytes());
        for (place, word) in file[TABLE..].chunks_exact_mut(8).zip(table) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        file
    }

    /// Texture 1 has 64 x 64 pixels in one packed chunk, 2 has 256 x 256 in two that are not packed.
    fn sample() -> Vec<u8> {
        let small = made(64, 1, |_, _| [200, 40, 88, 255]);
        let large = made(256, 0, |x, y| [x as u8, y as u8, 0, 255]);
        assert_eq!((small.len(), large.len()), (0x1000, 0x10000));
        let (one, two) = large.split_at(0x8000);
        store(&[(small, true), (one.to_vec(), false), (two.to_vec(), false)], &[about(64, 1, 1, 0x1000, false), about(256, 1, 0, 0x2000, true)])
    }

    /// The store with these changes, read again.
    fn changed(folder: &Folder, store: &Store, files: &[(&str, &Path)]) -> Store {
        let files: Vec<_> = files.iter().map(|(name, path)| (name.to_string(), path.to_path_buf())).collect();
        let (edits, errors) = edits(store, &files);
        assert!(errors.is_empty() && edits.len() == files.len(), "{errors:?}");
        let path = folder.0.join("new.ttpf");
        write(store, &edits, &mut File::create(&path).unwrap()).unwrap();
        read_back(&path, &edits).unwrap();
        assert!(verify(&path).unwrap().is_empty());
        Store::open(&path).unwrap()
    }

    fn is(store: &Store, number: usize, colour: [u8; 4]) -> bool {
        store.read(&store.textures[number]).unwrap().picture().unwrap().bytes.chunks_exact(4).all(|pixel| pixel == colour)
    }

    fn errors(store: &Store, files: &[(&str, &Path)]) -> String {
        edits(store, &files.iter().map(|(name, path)| (name.to_string(), path.to_path_buf())).collect::<Vec<_>>()).1.join("\n")
    }

    #[test]
    fn a_texture_is_replaced_and_all_else_stays() {
        let folder = Folder::new();
        let old_bytes = sample();
        let old = Store::open(&folder.file("s.ttpf", &old_bytes)).unwrap();
        assert_eq!(old.textures.iter().map(|entry| (entry.hash, entry.width, entry.levels, entry.start)).collect::<Vec<_>>(), [(1, 64, 1, 0x1000), (2, 256, 1, 0x2000)]);

        // what is there already changes nothing
        let texture = old.read(&old.textures[1]).unwrap();
        let png = folder.file("a/2.png", &texture.png().unwrap());
        let own = folder.file("b/2.dds", &dds::write(&texture, &texture.pictures().unwrap()));
        for (name, path) in [("0000000000000002.png", &png), ("0000000000000002.DDS", &own)] {
            let (edits, errors) = edits(&old, &[(name.into(), path.clone())]);
            assert!(edits.is_empty() && errors.is_empty(), "{errors:?}");
        }
        let mut same = Vec::new();
        write(&old, &[], &mut same).unwrap();
        assert!(same == old_bytes);

        // a PNG file, and one of blocks that say pink
        let one = old.read(&old.textures[0]).unwrap();
        let blocks = folder.file("pink.dds", &dds::write(&one, &[vec![[0x1F, 0xF8, 0x1F, 0xF8, 0, 0, 0, 0].repeat(256)]]));
        for path in [folder.picture("pink.png", 64, PINK), blocks] {
            let ending = path.extension().unwrap().to_str().unwrap();
            let new = changed(&folder, &old, &[(&format!("0000000000000001.{ending}"), &path)]);
            assert!(is(&new, 0, PINK) && new.chunks[0].codec() == ZLIB);
            let bytes = std::fs::read(&new.path).unwrap();
            let [from, to] = [&old, &new].map(|store| store.chunks[1].place() as usize);
            assert!((to + 0x1000 - from) % 0x1000 == 0 && bytes[to..] == old_bytes[from..] && bytes[0x100..0x200] == old_bytes[0x100..0x200]);
        }
    }

    #[test]
    fn textures_are_added() {
        let folder = Folder::new();
        let old = Store::open(&folder.file("s.ttpf", &sample())).unwrap();
        let (pink, green) = (folder.picture("pink.png", 64, PINK), folder.picture("green.png", 64, GREEN));
        let new = changed(&folder, &old, &[("0000000000000000.png", &pink), ("0000000000000003.png", &pink), ("0000000000000001.png", &green)]);
        // in the order of their hashes, and behind the old pages in the order that they were given in
        assert_eq!(new.textures.iter().map(|entry| (entry.hash, entry.start)).collect::<Vec<_>>(), [(0, 0x12000), (1, 0x1000), (2, 0x2000), (3, 0x13000)]);
        assert!(is(&new, 0, PINK) && is(&new, 1, GREEN) && is(&new, 3, PINK));
        assert!(new.read(&new.textures[2]).unwrap().data == old.read(&old.textures[1]).unwrap().data);
        let bytes = std::fs::read(&new.path).unwrap();
        assert_eq!((nyxara_core::resource::value::<u64>(&bytes, 8), new.chunks.last().map(|end| (end.start(), end.codec()))), (Some(0x14000), Some((0x14000, 1))));
        assert_eq!((new.chunks[1].place() - old.chunks[1].place()) % 0x1000, 0);
        // the hash of a name
        assert!(changed(&folder, &old, &[("Some_Name.png", &pink)]).find("some_name").is_some());
    }

    #[test]
    fn a_texture_gets_another_size() {
        let folder = Folder::new();
        let old = Store::open(&folder.file("s.ttpf", &sample())).unwrap();
        let new = changed(&folder, &old, &[("0000000000000001.png", &folder.picture("large.png", 256, GREEN))]);
        assert_eq!(new.textures.iter().map(|entry| (entry.hash, entry.width)).collect::<Vec<_>>(), [(1, 256), (2, 256)]);
        assert!(is(&new, 0, GREEN) && new.read(&new.textures[1]).unwrap().data == old.read(&old.textures[1]).unwrap().data);
        let error = errors(&old, &[("0000000000000001.png", &folder.picture("other.png", 128, GREEN))]);
        assert!(error.contains("has 64 x 64 pixels, and the file 128 x 128"), "{error}");
    }

    #[test]
    fn what_is_refused() {
        let folder = Folder::new();
        let old = Store::open(&folder.file("s.ttpf", &sample())).unwrap();
        let (pink, other) = (folder.picture("pink.png", 64, PINK), folder.picture("m/pink.png", 64, GREEN));
        let one = old.read(&old.textures[0]).unwrap();
        let dds = folder.file("one.dds", &dds::write(&one, &one.pictures().unwrap()));
        let broken = folder.file("broken.png", b"\x89PNG");
        for (files, part) in [
            (vec![("0000000000000001.png", &pink), ("0000000000000001.dds", &dds)], "two for 0000000000000001"),
            (vec![("a.jpg", &pink)], "a.jpg: textures are replaced by PNG and DDS files"),
            (vec![("0000000000000009.dds", &dds)], "from a PNG file only"),
            (vec![("0000000000000001.png", &broken)], "no complete PNG"),
            (vec![("nothing.png", &broken)], "no complete PNG"),
        ] {
            let files: Vec<(&str, &Path)> = files.into_iter().map(|(name, path)| (name, path.as_path())).collect();
            assert!(errors(&old, &files).contains(part), "{}", errors(&old, &files));
        }
        // of two mods the later one wins
        let files = [pink.clone(), other].map(|path| ("0000000000000001.png".to_string(), path));
        let (edits, errors_) = edits(&old, &files);
        assert!(edits.len() == 1 && errors_.is_empty() && edits[0].level == made_level(&old, GREEN));

        // stores that share textures by the bits of their hashes
        let shared = Store::open(&folder.file("x_1_3.ttpf", &sample())).unwrap();
        assert!(errors(&shared, &[("0000000000000006.png", &pink)]).contains("belongs in x_2_3.ttpf"));
        assert_eq!(errors(&shared, &[("0000000000000005.png", &pink)]), "");

        // damaged ones
        for (at, byte, part) in [(0, 0, "no texture store"), (4, 2, "a table of 2 words"), (5, 9, "has no pages"), (0x100, 0, "no index"), (0x10, 0, "no index"), (0x1B, 0x7C, "packed in way 15"), (0x108, 90, "would go into")] {
            let mut bytes = sample();
            bytes[at] = byte;
            let error = Store::open(&folder.file("d.ttpf", &bytes)).err().map(|error| format!("{error:#}")).unwrap_or_default();
            assert!(error.contains(part), "{at}: {error}");
        }
    }

    fn made_level(store: &Store, colour: [u8; 4]) -> Vec<u8> {
        let texture = store.read(&store.textures[0]).unwrap();
        Texture { data: made(64, 1, |_, _| colour), ..texture }.first_level().unwrap()
    }

    #[test]
    fn several_pictures_and_cubes() {
        let folder = Folder::new();
        // of 128 x 128 pixels with two levels, the second one in a tile that it does not share
        let pixels: Vec<Vec<u8>> = (0..6u8).map(|number| (0..0x3000u32).map(|at| (at * 7 >> 3) as u8 ^ number * 31).collect()).collect();
        let level = |picture: &Vec<u8>, part: Range<usize>| picture[part].to_vec();
        let two = about(128, 2, 1, 0x1000, true);
        let two = [two[0] | 1 << 28, two[1], two[2], 0];
        let blank = Entry::read(XBOX_SERIES.in_stores, two, 0);
        let probe = Store { path: PathBuf::new(), textures: Vec::new(), platform: XBOX_SERIES.in_stores, index: 0, chunks: Vec::new() };
        let layout = probe.blank(&blank).layout().unwrap();
        let total = layout.total as usize;
        assert_eq!((layout.levels[1].at, layout.levels[0].at as usize + layout.levels[0].bytes as usize), (0, total));
        let split = layout.levels[0].at as usize;
        // the small level of both, then the large one of both
        let array = [level(&pixels[0], 0..split), level(&pixels[1], 0..split), level(&pixels[0], split..total), level(&pixels[1], split..total)].concat();
        // of a cube, a chunk with something else first, then the pictures one after another
        let cube = about(128, 6, 10, 0x1000 + array.len() as u64, true);
        let cube = [cube[0] | 1 << 28, cube[1], cube[2], 0];
        let sides: Vec<u8> = pixels.iter().flat_map(|picture| &picture[..total]).copied().collect();
        let store = Store::open(&folder.file("s.ttpf", &store(&[(array, true), (vec![9; 0x1000], false), (sides.clone(), true)], &[two, cube]))).unwrap();
        let array = store.read(&store.textures[0]).unwrap();
        assert!(array.depth == 2 && array.data == sides[..2 * total]);
        let cube = store.read(&store.textures[1]).unwrap();
        assert!(cube.sort == Sort::Cube && cube.data == sides && cube.pictures().unwrap().len() == 6);
        assert_eq!(errors(&store, &[("0000000000000001.png", &folder.picture("a.png", 128, PINK))]).matches("only textures with one").count(), 1);
    }

    /// Pixels of 128 x 128 and 64 x 64, as `several_pictures_and_cubes` has them: the small level in a chunk before the large one.
    fn two_levels(folder: &Folder, name: &str, levels: u32, spoil: bool) -> Store {
        let one = about(128, 1, 1, 0x1000, true);
        let one = [one[0] | (levels - 1) << 28, one[1], one[2], 0];
        let right = Entry::read(XBOX_SERIES.in_stores, [one[0] & 0x0FFF_FFFF | 1 << 28, one[1], one[2], 0], 0);
        let probe = Store { path: PathBuf::new(), textures: Vec::new(), platform: XBOX_SERIES.in_stores, index: 0, chunks: Vec::new() };
        let layout = probe.blank(&right).layout().unwrap();
        let (split, total) = (layout.levels[0].at as usize, layout.total as usize);
        let mut file = store(&[(vec![0; split], true), ((0..total - split).map(|at| (at * at >> 5) as u8).collect(), true)], &[one]);
        if spoil {
            let start = Store::open(&folder.file(name, &file)).unwrap().chunks[1].place() as usize;
            file[start..start + 40].fill(0xEE);
        }
        Store::open(&folder.file(name, &file)).unwrap()
    }

    #[test]
    fn a_wrong_number_of_levels_is_put_right() {
        let folder = Folder::new();
        let [good, bad] = [("a.ttpf", 2), ("b.ttpf", 1)].map(|(name, levels)| two_levels(&folder, name, levels, false));
        assert_eq!([&good, &bad].map(|store| store.mended(&store.textures[0]).levels), [2, 2]);
        assert!(bad.textures[0].levels != 2 && verify(&bad.path).unwrap().len() == 1 && verify(&good.path).unwrap().is_empty());
        assert!(good.read(&good.textures[0]).unwrap().data == bad.read(&bad.textures[0]).unwrap().data);
        assert_eq!(good.ways(), [0, 2, 0]);
    }

    #[test]
    fn a_smaller_level_is_shown_if_the_largest_is_damaged() {
        let folder = Folder::new();
        let good = two_levels(&folder, "a.ttpf", 2, false);
        let (picture, level) = good.shown(&good.textures[0]).unwrap();
        assert_eq!((picture.width, picture.height, level), (128, 128, 0));
        let bad = two_levels(&folder, "b.ttpf", 2, true);
        assert!(bad.read(&bad.textures[0]).is_err());
        let (picture, level) = bad.shown(&bad.textures[0]).unwrap();
        assert_eq!((picture.width, picture.height, level), (64, 64, 1));
        assert!(picture.rgba().chunks(4).all(|pixel| pixel == [0, 0, 0, 255]));
    }

    #[test]
    fn mod_files_name_their_store() {
        assert_eq!(split("data/ttdb/ui/ttdb_ui.TTPF/a.png"), Some(("data/ttdb/ui/ttdb_ui.TTPF", "a.png")));
        assert_eq!(split("data.rpf/x.ztd/a.png"), None);
    }

    fn stores_of_the_game() -> Vec<PathBuf> {
        let Ok(folder) = std::env::var("NYXARA_GAME_DIR") else { return Vec::new() };
        nyxara_core::context::files_in(Path::new(&folder), true).unwrap().into_iter().filter(|path| path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("ttpf"))).collect()
    }

    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn all_stores_of_the_game() {
        let (mut textures, mut plain) = (0, 0);
        for path in stores_of_the_game() {
            let store = Store::open(&path).unwrap();
            assert_eq!(verify(&path).unwrap(), [""; 0], "{}", path.display());
            assert!(store.textures.is_sorted_by_key(|entry| entry.hash));
            textures += store.textures.len();
            plain += store.textures.iter().filter(|entry| store.is_plain(entry)).count();
        }
        println!("{textures} textures, {plain} of them single pictures in known formats");
        assert!(plain > 0);
    }

    /// Of every so many textures of the game (NYXARA_STEP), the files they become change nothing, and with pictures of
    /// colours that are brighter than a PNG file can show, their DDS files.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn textures_of_the_game_come_back() {
        use rayon::prelude::*;
        let step = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(50);
        let folder = Folder::new();
        let counts: Vec<[usize; 2]> = stores_of_the_game().par_iter().map(|path| {
            let store = Store::open(path).unwrap();
            let mut counts = [0; 2];
            for entry in store.textures.iter().filter(|entry| store.is_plain(entry)).step_by(step) {
                let texture = store.read(entry).unwrap_or_else(|error| panic!("{}: {:016x}: {error:#}", path.display(), entry.hash));
                let (mut data, about) = (texture.data.clone(), format!("{}: {}", path.display(), texture.name));
                let file = dds::write(&texture, &texture.pictures().unwrap());
                assert!(!Given::Dds(file).put(&texture, &mut data).unwrap(), "{about}");
                counts[0] += 1;
                if let Ok(png) = texture.png() {
                    assert!(!Given::Png(Picture::read(&png).unwrap()).put(&texture, &mut data).unwrap() && data == texture.data, "{about}");
                    counts[1] += 1;
                }
            }
            counts
        }).collect();
        drop(folder);
        let sum = |which: usize| counts.iter().map(|count| count[which]).sum::<usize>();
        println!("{} textures as DDS files, {} as PNG files", sum(0), sum(1));
        assert!(sum(1) > 0 && texture::format_name(71).starts_with("BC1"));
    }

    /// The store of the menus with a texture in another size: all others are as they were.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn a_store_of_the_game_with_another_size() {
        let Some(path) = stores_of_the_game().into_iter().find(|path| path.ends_with("ttdb/ui/ttdb_ui.ttpf")) else { return };
        let folder = Folder::new();
        let old = Store::open(&path).unwrap();
        let entry = old.textures.iter().find(|entry| (entry.width, entry.height) == (128, 128) && old.is_plain(entry)).unwrap();
        let new = changed(&folder, &old, &[(&format!("{:016x}.png", entry.hash), &folder.picture("new.png", 256, GREEN))]);
        assert_eq!(new.textures.len(), old.textures.len());
        assert_eq!(new.find(&format!("{:016x}", entry.hash)).map(|entry| entry.width), Some(256));
        for (one, other) in old.textures.iter().zip(&new.textures).filter(|(one, _)| one.hash != entry.hash && old.is_plain(one)).step_by(old.textures.len() / 200 + 1) {
            assert!(one.hash == other.hash && old.read(one).unwrap().data == new.read(other).unwrap().data);
        }
    }
}
