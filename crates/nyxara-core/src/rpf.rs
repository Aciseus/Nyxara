//! The game's archives (RPF9): the files in one, and their contents.

use flate2::read::{DeflateDecoder, ZlibDecoder};
use nyxara_core::bytes::Numbers;
use nyxara_core::crypto::ctr_stripes;
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::exe::{Exe, FOR_FILES};
use nyxara_core::platform::{self, Platform};
use nyxara_core::table::{self, Table, HEADER};
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use nyxara_core::table::Header;

/// What an archive starts with.
pub const MAGIC: [u8; 4] = *b"9FPR";

/// Something that bytes can be read from: a file, or an archive in memory.
pub trait Source: Send + Sync {
    /// This many bytes from `at` on.
    fn bytes(&self, at: u64, count: usize) -> Result<Vec<u8>>;
    /// All of it, where that is in reach without copying it.
    fn whole(&self) -> &[u8] { &[] }
}

/// A file that Windows keeps in reach, so that reading small pieces of it is quick.
struct Mapped(memmap2::Mmap);

impl Source for Mapped {
    fn whole(&self) -> &[u8] { &self.0 }

    fn bytes(&self, at: u64, count: usize) -> Result<Vec<u8>> {
        let part = usize::try_from(at).ok().and_then(|at| self.0.get(at..at.checked_add(count)?));
        part.map(<[u8]>::to_vec).with_context(|| format!("the file ends before 0x{at:X} + 0x{count:X}"))
    }
}

/// A file as a source, and its length.
pub fn map(path: &Path) -> Result<(Arc<dyn Source>, u64)> {
    let map = || {
        let file = File::open(path)?;
        // changed by another program while it is open, the file would read differently: a mistake in the
        // archive, which is reported like any other
        unsafe { memmap2::Mmap::map(&file) }
    };
    let map = map().with_context(|| format!("opening {}", path.display()))?;
    let len = map.len() as u64;
    Ok((Arc::new(Mapped(map)), len))
}

/// How a file is encrypted: with which key, from which count on, and which parts of it (`crypto::stripes`).
#[derive(Clone, Debug)]
pub struct Cipher {
    pub stripes: [u64; 4],
    pub count: [u8; 16],
    pub key: u32,
}

/// A piece of a file that is compressed on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// `Chunk::AS_IS` or `Chunk::ZLIB`; the game knows more, which its archives do not use
    pub method: u8,
    pub unpacked: u32,
    pub stored: u32,
    /// how many zeros follow the stored bytes, up to the next multiple of 16
    pub zeros: u32,
}

/// Where a chunk's description, a 64 bit number, has its parts: the first bit and the number of bits.
struct Fields {
    size: (u32, u32),
    /// the stored bytes with their padding, in units of 16
    room: Option<(u32, u32)>,
    pad: Option<(u32, u32)>,
    /// the stored bytes alone
    stored: Option<(u32, u32)>,
    /// the place among the file's chunks, in units of 16
    start: Option<(u32, u32)>,
    codec: (u32, u32),
    /// what the size is counted in
    unit: u64,
    /// sizes are written as what is missing to 64 KiB
    missing: bool,
}

const BLANK: Fields = Fields { size: (0, 0), room: None, pad: None, stored: None, start: None, codec: (0, 0), unit: 1, missing: false };

/// The three formats: for resources, for other files, and for both in some small archives.
fn fields(format: u8) -> Result<Fields> {
    Ok(match format {
        2 => Fields { size: (0, 24), unit: 16, room: Some((32, 24)), pad: Some((58, 4)), codec: (62, 2), ..BLANK },
        3 => Fields { size: (0, 16), missing: true, stored: Some((16, 16)), start: Some((32, 28)), codec: (60, 2), ..BLANK },
        4 => Fields { size: (0, 28), room: Some((28, 24)), pad: Some((52, 4)), codec: (56, 2), ..BLANK },
        _ => bail!("chunks described in a way Nyxara does not know ({format})"),
    })
}

impl Chunk {
    pub const AS_IS: u8 = 0;
    pub const ZLIB: u8 = 3;

    /// The bytes it takes in the archive.
    pub fn room(&self) -> usize {
        self.stored as usize + self.zeros as usize
    }

    pub fn from_word(word: u64, format: u8) -> Result<Chunk> {
        let fields = fields(format)?;
        let get = |(first, bits): (u32, u32)| word >> first & ((1 << bits) - 1);
        let full = |number: u64| if fields.missing { 0x1_0000 - number } else { number };
        let size = full(get(fields.size)) * fields.unit;
        let (stored, pad) = match fields.stored {
            Some(place) => { let stored = full(get(place)); (stored, stored.next_multiple_of(16) - stored) }
            None => {
                let pad = fields.pad.map_or(0, get);
                ((fields.room.map_or(0, get) * 16).checked_sub(pad).context("a chunk smaller than its padding")?, pad)
            }
        };
        Ok(Chunk { stored: stored as u32, zeros: pad as u32, unpacked: size as u32, method: get(fields.codec) as u8 })
    }

    /// The description of this chunk, which starts `start` bytes behind the first one of its file.
    pub fn to_word(self, format: u8, start: u64) -> Result<u64> {
        let fields = fields(format)?;
        ensure!(self.stored > 0 && self.zeros < 16 && self.room() % 16 == 0, "a chunk of {} bytes with {} more", self.stored, self.zeros);
        let mut word = 0;
        let mut put = |place: Option<(u32, u32)>, number: u64, unit: u64| {
            let Some((first, bits)) = place else { return Ok(()) };
            ensure!(number % unit == 0 && number / unit < 1 << bits, "a chunk of {} bytes ({} stored) cannot be described in format {format}", self.unpacked, self.stored);
            word |= number / unit << first;
            Ok(())
        };
        // 64 KiB is written as 0, so nothing cannot be
        let full = |number: u32| if fields.missing { 0x1_0000u64.checked_sub(number.into()).filter(|_| number > 0).unwrap_or(u64::MAX) } else { number.into() };
        put(Some(fields.size), full(self.unpacked), fields.unit)?;
        put(fields.stored, full(self.stored), 1)?;
        put(fields.room, self.room() as u64, 16)?;
        put(fields.pad, self.zeros.into(), 1)?;
        put(fields.start, start, 16)?;
        put(Some(fields.codec), self.method.into(), 1)?;
        Ok(word)
    }

    /// Adds the contents to `out`. `piece` is the chunk as stored, with its padding.
    fn unpack(&self, piece: &[u8], out: &mut Vec<u8>) -> Result<()> {
        let piece = &piece[..self.stored as usize];
        match self.method {
            Chunk::AS_IS => out.extend(piece.iter().take(self.unpacked as usize)),
            Chunk::ZLIB => {
                let got = ZlibDecoder::new(piece).take(u64::from(self.unpacked) + 1).read_to_end(out)?;
                ensure!(got == self.unpacked as usize, "a chunk of {} bytes has other contents than it should", self.unpacked);
            }
            other => bail!("compressed in a way Nyxara does not know ({other})"),
        }
        Ok(())
    }
}

/// Where a file lies, as one of the three place columns says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub kind: u8,
    pub deflate: bool,
    pub at: u64,
    pub stored: u64,
    pub size: u64,
    /// the part of `size` that is a resource's first block
    pub first: u64,
}

pub(crate) const PLACES: [u64; 3] = [table::RESOURCE_PLACE, table::PLACE, table::SHORT_PLACE];
/// The bits of a resource's first word that count its first block; the others mean something else.
const VIRTUAL: u32 = 0x7FFF_FFF0;

impl Spot {
    pub fn read(column: u64, value: &[u8]) -> Result<Spot> {
        let bits = |at: usize, count: u32| Ok::<u64, nyxara_core::error::Error>(value.u64_at(at)? & ((1 << count) - 1));
        let short = |at: usize| value.u32_at(at).map(u64::from);
        let byte = |at: usize| value.get(at).copied().context("a place cut short");
        Ok(match column {
            table::RESOURCE_PLACE => {
                let virt = u64::from(value.u32_at(0)? & VIRTUAL);
                Spot { at: short(12)? * 16, stored: short(8)? * 16, size: virt + (short(4)? & !15), first: virt, kind: byte(16)?, deflate: false }
            }
            table::PLACE => Spot { at: bits(0, 40)? * 16, stored: bits(8, 40)? * 16, size: bits(16, 44)?, first: 0, kind: byte(5)?, deflate: byte(6)? == 1 },
            _ => Spot { at: short(4)? * 16, stored: short(0)? * 16, size: bits(8, 48)?, first: 0, kind: byte(14)?, deflate: byte(15)? == 1 },
        })
    }

    /// Puts everything but `deflate` into `value`, whose other bits stay as they are.
    pub fn write(&self, column: u64, value: &mut [u8]) -> Result<()> {
        let mut put = |at: usize, count: u32, number: u64| {
            ensure!(number < 1 << count, "a file too large or too far into the archive for its table of contents");
            let bytes = count as usize / 8;
            for (n, byte) in value[at..at + bytes].iter_mut().enumerate() {
                *byte = (number >> (8 * n)) as u8;
            }
            if count % 8 != 0 {
                value[at + bytes] = value[at + bytes] & 0xF0 | (number >> (8 * bytes)) as u8;
            }
            Ok(())
        };
        ensure!(self.at % 16 == 0 && self.stored % 16 == 0, "a file that does not start or end at a multiple of 16");
        let (offset, stored) = (self.at / 16, self.stored / 16);
        match column {
            table::RESOURCE_PLACE => {
                put(8, 32, stored)?;
                put(12, 32, offset)?;
                let first = value.u32_at(0)?;
                let virt = u32::try_from(self.first).ok().filter(|virt| virt & !VIRTUAL == 0).context("a resource's first block of an odd size")?;
                value[..4].copy_from_slice(&(first & !VIRTUAL | virt).to_le_bytes());
            }
            table::PLACE => {
                put(0, 40, offset)?;
                put(5, 8, self.kind.into())?;
                put(8, 40, stored)?;
                put(16, 44, self.size)?;
            }
            _ => {
                put(0, 32, stored)?;
                put(4, 32, offset)?;
                put(8, 48, self.size)?;
                put(14, 8, self.kind.into())?;
            }
        }
        Ok(())
    }
}

/// A file in an archive.
#[derive(Clone, Debug)]
pub struct Entry {
    /// its type (`Exe::ext`); 0 is an archive
    pub kind: Option<u8>,
    /// `hash::name64` and `hash::joaat` of its name
    pub name: u64,
    pub short: Option<u32>,
    pub digest: Option<u64>,
    /// the bytes of its contents
    pub size: u64,
    /// how many of them are a resource's first block, for the processor; the others are for the graphics chip.
    /// 0 in files that are no resources
    pub first: u64,
    /// where it starts in the archive, and the bytes it takes there
    pub at: u64,
    pub stored: u64,
    /// without chunks: whether the contents are compressed as a whole
    pub deflate: bool,
    /// how the chunks are described, 0 without any
    pub chunk_form: u8,
    /// none: the contents are not in chunks
    pub chunks: Vec<Chunk>,
    pub cipher: Option<Cipher>,
}

impl Table {
    pub fn entries(&self) -> Result<Vec<Entry>> {
        let places = PLACES.map(|place| self.column(place));
        let [name, short, cipher, chunks, digest] = [table::NAME, table::SHORT_HASH, table::CIPHER, table::CHUNKS, table::DIGEST].map(|hash| self.column(hash));
        let bytes = &self.bytes[..];
        let entry = |file: usize| -> Result<Entry> {
            let find = |column: Option<usize>| column.map_or(Ok(None), |column| self.value(file, column));
            let mut spot = None;
            for (column, number) in PLACES.into_iter().zip(places) {
                if let (None, Some(at)) = (spot, find(number)?) {
                    spot = Some(Spot::read(column, &bytes[at..])?);
                }
            }
            let spot = spot.context("nothing says where it lies")?;
            let cipher = find(cipher)?.map(|at| {
                let kind = bytes.u16_at(at + 4)?;
                ensure!(kind == 0x11, "encrypted in a way Nyxara does not know (0x{kind:X})");
                let part = |n: usize| bytes.u64_at(at + 0x18 + 8 * n);
                Ok(Cipher { key: bytes.u32_at(at)?, count: bytes.part(at + 6)?, stripes: [part(0)?, part(1)?, part(2)?, part(3)?] })
            });
            let (chunk_fmt, chunks) = match find(chunks)? {
                Some(at) => {
                    let [.., format] = bytes.part::<8>(at)?;
                    (format, self.chunk_list(at)?.into_iter().map(|word| Chunk::from_word(word, format)).collect::<Result<_>>()?)
                }
                None => (0, Vec::new()),
            };
            Ok(Entry {
                name: find(name)?.map_or(Ok(file as u64), |at| bytes.u64_at(at))?,
                short: find(short)?.map(|at| bytes.u32_at(at)).transpose()?,
                kind: Some(spot.kind).filter(|&ty| ty != 0xFF),
                at: spot.at,
                stored: spot.stored,
                size: spot.size,
                cipher: cipher.transpose()?,
                chunks,
                chunk_form: chunk_fmt,
                deflate: spot.deflate,
                digest: find(digest)?.map(|at| bytes.u64_at(at)).transpose()?,
                first: spot.first,
            })
        };
        (0..self.header.entries()).map(|file| entry(file).with_context(|| format!("file {file}"))).collect()
    }
}

/// An open archive.
pub struct Archive {
    /// What it is called in lists and messages, such as `levels.rpf/0123456789abcdef.rpf`.
    pub label: String,
    pub platform: &'static Platform,
    pub entries: Vec<Entry>,
    pub header: Header,
    /// What it is read from, where it starts there, and its length.
    pub source: Arc<dyn Source>,
    pub start: u64,
    pub len: u64,
    /// The file that it is in; empty if it is not in one.
    pub path: PathBuf,
}

impl Archive {
    pub fn open(exe: &Exe, path: &Path) -> Result<Archive> {
        let (source, len) = map(path)?;
        let label = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Archive::inside(exe, label, 0..len, source, path)
    }

    /// The archive in this part of `source`. `path` is the file that this reads, if it is one.
    pub fn inside(exe: &Exe, label: String, part: Range<u64>, source: Arc<dyn Source>, path: &Path) -> Result<Archive> {
        let start = part.start;
        let read = || {
            let header = Header(source.bytes(start, HEADER)?.part(0)?);
            ensure!(header.0.starts_with(&MAGIC), "not an archive of GTA VI");
            let [zero, letter] = [header.0[0x18], header.0[0x19]];
            let platform = platform::by_letter(letter)?;
            ensure!(zero == 0, "a header Nyxara does not know (0x{zero:02X} at 0x18)");
            ensure!(platform.letter == exe.platform.letter, "an archive for {}, but the game is for {}", platform.name, exe.platform.name);
            ensure!((HEADER..0x1000_0000).contains(&header.size()), "a table of contents of {} bytes", header.size());
            let table = Table::open(exe, source.bytes(start, header.size())?)?;
            Ok((platform, table.entries()?, header))
        };
        let (platform, entries, header) = read().with_context(|| format!("reading {label}"))?;
        Ok(Archive { label, platform, entries, header, source, start, len: part.end - start, path: path.to_path_buf() })
    }

    /// The archive that `entry` is, called `label/name`.
    pub fn nested(&self, exe: &Exe, entry: &Entry, name: &str) -> Result<Archive> {
        ensure!(entry.cipher.is_none() && entry.chunks.is_empty(), "{}/{name} is encrypted or compressed, so it cannot be opened as an archive", self.label);
        let start = self.start + entry.at;
        Archive::inside(exe, format!("{}/{name}", self.label), start..start + entry.stored, self.source.clone(), &self.path)
    }

    /// Whether `entry` is an archive, by how it starts.
    pub fn is_archive(&self, entry: &Entry) -> bool {
        let plain = entry.cipher.is_none() && entry.chunks.is_empty() && entry.stored >= HEADER as u64;
        plain && self.source.bytes(self.start + entry.at, MAGIC.len()).is_ok_and(|start| start == MAGIC)
    }

    /// The table of contents, decrypted.
    pub fn table(&self, exe: &Exe) -> Result<Table> {
        Table::open(exe, self.source.bytes(self.start, self.header.size())?).with_context(|| format!("reading {}", self.label))
    }

    /// The bytes of `entry` as they are in the archive.
    pub fn read_raw(&self, entry: &Entry) -> Result<Vec<u8>> {
        self.source.bytes(self.start + entry.at, entry.stored as usize).with_context(|| format!("reading {:016x} of {}", entry.name, self.label))
    }

    /// The contents of `entry`.
    pub fn read(&self, exe: &Exe, entry: &Entry) -> Result<Vec<u8>> {
        let mut stored = self.read_raw(entry)?;
        let chunked: usize = entry.chunks.iter().map(Chunk::room).sum();
        // the chunks stand at the end: a resource has 16 bytes before them
        let start = if chunked == 0 { 0 } else { stored.len().checked_sub(chunked).context("more chunks than stored bytes")? };
        let body = &mut stored[start..];
        if let Some(cipher) = &entry.cipher {
            let key = exe.key(cipher.key, FOR_FILES)?;
            if let Some(chunk) = entry.chunks.first().filter(|chunk| chunk.method == Chunk::ZLIB) {
                exe.encrypting_is(|tables| {
                    let mut piece = body[..chunk.room()].to_vec();
                    ctr_stripes(tables, key, &cipher.count, &mut piece, cipher.stripes);
                    chunk.unpack(&piece, &mut Vec::new()).is_ok()
                });
            }
            ctr_stripes(exe.encrypting(), key, &cipher.count, body, cipher.stripes);
        }
        let size = entry.size as usize;
        if !entry.chunks.is_empty() {
            let mut out = Vec::with_capacity(size.min(1 << 30));
            let mut rest = &body[..];
            for chunk in &entry.chunks {
                let (piece, after) = rest.split_at(chunk.room());
                chunk.unpack(piece, &mut out).with_context(|| format!("reading {:016x} of {}", entry.name, self.label))?;
                rest = after;
            }
            return Ok(out);
        }
        if entry.deflate {
            let mut out = Vec::new();
            DeflateDecoder::new(&stored[..]).take(entry.size + 1).read_to_end(&mut out)?;
            ensure!(out.len() == size, "{:016x} of {} has other contents than it should", entry.name, self.label);
            return Ok(out);
        }
        stored.truncate(size);
        Ok(stored)
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::rpf::*;

    #[test]
    fn chunk_descriptions_keep_everything() {
        let chunk = |stored: u32, size, codec| Chunk { stored, zeros: stored.next_multiple_of(16) - stored, unpacked: size, method: codec };
        for (chunk, format, start) in [(chunk(40, 160, 3), 2, 0), (chunk(0x1F0_0001, 0x200_0000, 3), 2, 48), (chunk(1, 1, 0), 3, 0), (chunk(0x1_0000, 0x1_0000, 0), 3, 0x3_0000), (chunk(77, 0x1_0000, 3), 3, 160), (chunk(99_999, 0x54_3210, 3), 4, 0)] {
            assert_eq!(Chunk::from_word(chunk.to_word(format, start).unwrap(), format).unwrap(), chunk);
        }
        // two of the game's own
        assert_eq!(Chunk::from_word(0x3000_0000_FE12_FC30, 3).unwrap(), chunk(494, 976, 3));
        assert_eq!(chunk(53_869, 0x1_0000, 3).to_word(3, 53_712).unwrap(), 0x3000_0D1D_2D93_0000);
        // too large, not a multiple of 16, nothing, and an unknown format
        for (chunk, format) in [(chunk(16, 0x1_0001, 0), 3), (chunk(16, 24, 0), 2), (chunk(0, 16, 0), 3), (chunk(16, 0, 0), 3), (chunk(16, 16, 0), 5)] {
            assert!(chunk.to_word(format, 0).is_err(), "{chunk:?}, format {format}");
        }
        assert!(Chunk::from_word(0, 1).is_err());
    }

    #[test]
    fn places_keep_the_bits_around_them() {
        for (column, width, virt) in [(table::PLACE, 24, 0), (table::SHORT_PLACE, 16, 0), (table::RESOURCE_PLACE, 20, 0x3450)] {
            let mut value = vec![0xAA; width];
            if virt > 0 {
                value[4..8].copy_from_slice(&0x1237u32.to_le_bytes());
            }
            let spot = Spot { at: 0xE_3456_7890, stored: 0x7_6540, size: if virt > 0 { virt + 0x1230 } else { 0x7_7777 }, first: virt, kind: if virt > 0 { 0xAA } else { 5 }, deflate: false };
            let before = value.clone();
            spot.write(column, &mut value).unwrap();
            assert_eq!(Spot::read(column, &value).unwrap(), spot);
            Spot::read(column, &before).unwrap().write(column, &mut value).unwrap();
            assert_eq!(value, before);
            assert!(Spot { at: 1 << 45, ..spot }.write(column, &mut value).is_err() && Spot { stored: 8, ..spot }.write(column, &mut value).is_err());
        }
    }

    /// A damaged table is an error, never a crash.
    #[test]
    fn damaged_tables_are_refused() {
        let mut good = vec![0; 0xC0];
        good[..4].copy_from_slice(&MAGIC);
        for (at, byte) in [(4, 0xC0), (8, 0xC0), (0x20, 2), (0x24, 2), (0x2C, 1), (0x2D, 1), (0x72, 1), (0x73, 1)] {
            good[at] = byte;
        }
        for (at, hash, width, from) in [(0x40, table::PLACE, 24, 0), (0x58, table::NAME, 8, 48)] {
            good[at..at + 8].copy_from_slice(&hash.to_le_bytes());
            (good[at + 8], good[at + 12], good[at + 16]) = (2, from, width);
        }
        let read = |bytes: &[u8]| Table::plain(bytes.to_vec()).and_then(|table| { let files = table.entries()?; table.lists()?; Ok(files.len()) });
        assert_eq!(read(&good).unwrap(), 2);
        let mut dice = 1u32;
        for at in 0..good.len() {
            for byte in 0..=255 {
                let mut bad = good.clone();
                bad[at] = byte;
                let _ = read(&bad);
                dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                bad[(dice >> 8) as usize % good.len()] = (dice >> 24) as u8;
                let _ = read(&bad);
            }
            assert!(read(&good[..at]).is_err());
        }
    }
}
