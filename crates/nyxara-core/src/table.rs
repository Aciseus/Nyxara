//! An archive's table of contents.
//!
//! It opens with a header of 64 bytes and a list of chunks: the key of the parts behind the signature, the
//! signature, the file types in the archive, and some more. Then come the files, kept like a database:
//! each fact about them (its hash, where it lies, how it is compressed) is a column, a column holds each of
//! its values once, and a file has a number for each column that says which value is its own. Some columns
//! stand apart in a trailer built in the same way.
//!
//! A few values say how far behind them a list of numbers starts. All such lists of a section stand after
//! its values, those of a column together.

use nyxara_core::bytes::Numbers;
use nyxara_core::crypto::cbc_decrypt;
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::exe::{Exe, FOR_TABLES};
use std::collections::HashSet;
use std::ops::Range;

pub const HEADER: usize = 0x40;
/// A column's description: hash, number of values, place of the first, length of each, two more numbers.
pub const COLUMN: usize = 24;

/// The chunks that matter here.
pub const KEY_CHUNK: u16 = 1;
pub const SIGNATURE_CHUNK: u16 = 6;
pub const TYPES_CHUNK: u16 = 9;

pub const NAME: u64 = 0x73BC_B72D_CE74_F11F;
pub const SHORT_HASH: u64 = 0xB707_6B62_45D3_5FB5;
/// The three ways to say where a file lies: any file, a resource, and a shorter one for any file.
pub const PLACE: u64 = 0x33F7_0DFA_F2C5_0989;
pub const RESOURCE_PLACE: u64 = 0xBA18_0AFB_232D_1B4B;
pub const SHORT_PLACE: u64 = 0x4EAA_16DD_8299_95BC;
pub const CIPHER: u64 = 0x2860_30A3_58A7_89FB;
pub const CHUNKS: u64 = 0xE0C1_2D7A_5D48_84C5;
pub const DIGEST: u64 = 0xB6F5_BDB2_C66D_A2E9;
/// The column whose lists hold blocks of bytes, see `Holds::Blocks`.
pub const BLOCKS: u64 = 0x5A9C_2ED4_8D5E_0959;

/// What the values of a column are, as far as moving them goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Holds {
    /// Nothing that depends on where the value stands.
    Itself,
    /// The distance to a list of chunk descriptors and their number.
    ChunkList,
    /// The distance to a list, at this place in the value.
    List(usize),
    /// The distance to a list of { u16 key, u16, u32 distance, u32 length }, and how many there are. Those
    /// distances lead to blocks of bytes and count from the value too.
    Blocks,
}

/// The columns known. One that is not could point somewhere, so its archive cannot be written anew.
const COLUMNS: [(u64, Holds); 22] = [
    (NAME, Holds::Itself),
    (SHORT_HASH, Holds::Itself),
    (PLACE, Holds::Itself),
    (RESOURCE_PLACE, Holds::Itself),
    (SHORT_PLACE, Holds::Itself),
    (CIPHER, Holds::Itself),
    (DIGEST, Holds::Itself),
    (CHUNKS, Holds::ChunkList),
    (BLOCKS, Holds::Blocks),
    (0x14BB_5EE5_D9F2_9CA6, Holds::List(0)),
    (0x14DC_DA11_3546_FB3E, Holds::List(0)),
    (0x2455_5172_AC4A_2929, Holds::List(0)),
    (0x2B55_1F38_BCA3_8F34, Holds::List(0)),
    (0x97C2_7D97_4803_FFEC, Holds::List(0)),
    (0xD07A_10F0_4686_160D, Holds::List(0)),
    (0xF87F_70B4_5142_A585, Holds::List(0)),
    (0xEA2E_6490_2A50_E4B8, Holds::List(4)),
    (0x354D_34A2_F990_40D1, Holds::Itself),
    (0x658E_1EF6_E7B6_29CA, Holds::Itself),
    (0x9045_6C0F_BC4D_5746, Holds::Itself),
    (0x938F_A71D_A04C_F30D, Holds::Itself),
    (0xEACD_FB5A_68C9_9445, Holds::Itself),
];
pub fn holds(column: u64) -> Option<Holds> {
    COLUMNS.iter().find(|known| known.0 == column).map(|known| known.1)
}

#[derive(Clone)]
pub struct Header(pub [u8; HEADER]);

impl Header {
    fn half(&self, at: usize) -> usize {
        u16::from_le_bytes([self.0[at], self.0[at + 1]]).into()
    }
    fn word(&self, at: usize) -> usize {
        self.0.u32_at(at).unwrap() as usize
    }
    /// The bytes of the whole table, this header included, and those before the trailer.
    pub fn size(&self) -> usize { self.word(4) }
    pub fn trailer(&self) -> usize { self.word(8) }
    /// Something the game's archives have here; 0 in one that Nyxara wrote.
    pub fn by_nyxara(&self) -> bool { self.word(0xC) == 0 }
    pub fn id(&self) -> u64 { self.0.u64_at(0x10).unwrap() }
    pub fn chunks(&self) -> usize { self.half(0x1A) }
    pub fn chunk_bytes(&self) -> usize { self.word(0x1C) }
    pub fn columns(&self) -> usize { self.half(0x20) }
    pub fn trailer_columns(&self) -> usize { self.half(0x22) }
    pub fn entries(&self) -> usize { self.word(0x24) }
    /// The bytes of the numbers that say which value is a file's own.
    pub fn number_bytes(&self) -> usize { self.0[0x2C].into() }
    /// How the table is encrypted: 0, or a type in the upper seven bits and 1 in the last.
    pub fn cipher(&self) -> u8 { self.0[0x2E] }
    /// How many of the chunks' bytes are behind the signature, and so encrypted with the archive's own key.
    pub fn chunk_bytes_behind(&self) -> usize { self.word(0x30) }

    /// Where the chunks start: after their list, which is filled up to 16 bytes.
    pub fn chunks_at(&self) -> usize {
        HEADER + (self.chunks() * 8).next_multiple_of(16)
    }

    /// The parts of the table that are encrypted each on its own: up to the signature, behind it, trailer.
    pub fn sealed(&self) -> Result<[Range<usize>; 3]> {
        let split = (self.chunks_at() + self.chunk_bytes()).checked_sub(self.chunk_bytes_behind()).context("more chunks behind the signature than there are")?;
        let parts = [HEADER..split, split..self.trailer(), self.trailer()..self.size()];
        ensure!(parts.iter().all(|part| part.start <= part.end && part.len() % 16 == 0), "the encrypted parts do not fit the table");
        Ok(parts)
    }

    /// The number of the key that the first part is encrypted with.
    pub fn first_key(&self) -> Result<u32> {
        match self.cipher() {
            3 => Ok(1),
            9 => Ok(0x1000_0001),
            other => bail!("encrypted in a way Nyxara does not know ({other})"),
        }
    }
}

/// The key and the first mix that the chunk `KEY_CHUNK` gives for the parts behind the signature.
pub fn own_key(table: &[u8], header: &Header) -> Result<Option<(u32, [u8; 16])>> {
    let list = table.get(HEADER..HEADER + header.chunks() * 8).context("the list of chunks is cut short")?;
    let Some(found) = list.chunks_exact(8).find(|chunk| chunk.u16_at(0).unwrap() == KEY_CHUNK) else { return Ok(None) };
    let at = header.chunks_at() + found.u32_at(4)? as usize;
    Ok(Some((table.u32_at(at)?, table.part(at + 6)?)))
}

pub struct Column {
    pub hash: u64,
    /// How many different values there are, and the bytes of each.
    pub values: usize,
    pub width: usize,
    /// Where the first stands, from the start of its section's values.
    pub from: usize,
    /// Its description as stored.
    pub raw: [u8; COLUMN],
}

pub struct Chunk {
    pub id: u16,
    /// the number next to its id, 0 or 1
    pub flag: u16,
    pub at: Range<usize>,
}

/// The main part or the trailer: its columns, where its numbers and values start, and its end.
struct Section {
    columns: Range<usize>,
    numbers: usize,
    values: usize,
    end: usize,
}

/// All lists that the values of a column lead to.
#[derive(Clone)]
pub struct Lists {
    pub column: usize,
    pub at: Range<usize>,
}

pub struct Table {
    /// Header and all, decrypted.
    pub bytes: Vec<u8>,
    pub header: Header,
    pub columns: Vec<Column>,
    pub chunks: Vec<Chunk>,
    sections: [Section; 2],
}

impl Table {
    /// The table in `stored`, which is decrypted if its header says so.
    pub fn open(exe: &Exe, mut stored: Vec<u8>) -> Result<Table> {
        let header = Header(stored.part(0)?);
        if header.cipher() != 0 {
            let parts = header.sealed()?;
            ensure!(stored.len() == header.size() && parts[0].len() >= 16, "the table is cut short");
            let key = exe.key(header.first_key()?, FOR_TABLES)?;
            let mix = exe.first_mix(header.cipher() >> 1, key, &stored.part(HEADER)?)?;
            let [first, rest @ ..] = parts;
            cbc_decrypt(exe.decrypting(), key, &mix, &mut stored[first]);
            if let Some((number, mix)) = own_key(&stored, &header)? {
                let key = exe.key(number, FOR_TABLES)?;
                for part in rest {
                    cbc_decrypt(exe.decrypting(), key, &mix, &mut stored[part]);
                }
            }
        }
        Table::plain(stored)
    }

    /// The table in `bytes`, which are not encrypted.
    pub fn plain(bytes: Vec<u8>) -> Result<Table> {
        let header = Header(bytes.part(0)?);
        let (all, apart, files, number) = (header.columns(), header.trailer_columns(), header.entries(), header.number_bytes());
        ensure!(bytes.len() == header.size() && header.trailer() <= bytes.len(), "the table does not end where its header says");
        ensure!([1, 2, 4].contains(&number) && apart <= all && header.0[0x2D] & 1 == 1, "a table of another make");
        let list = (header.chunks_at() + header.chunk_bytes()).next_multiple_of(16);
        let section = |columns: Range<usize>, start: usize, end: usize| {
            let numbers = start.next_multiple_of(number);
            let values = (numbers + columns.len() * files * number).next_multiple_of(8);
            ensure!(values <= end, "the table is too short for its {files} files");
            Ok(Section { columns, numbers, values, end })
        };
        let main = section(0..all - apart, list + all * COLUMN, header.trailer())?;
        let trailer = section(all - apart..all, header.trailer(), bytes.len())?;
        let columns = bytes[list..].chunks_exact(COLUMN).take(all).map(|raw| {
            let raw: [u8; COLUMN] = raw.try_into().unwrap();
            let numbers = [8, 12].map(|at| raw.u32_at(at).unwrap() as usize);
            Column { hash: raw.u64_at(0).unwrap(), values: numbers[0], from: numbers[1], width: raw.u16_at(16).unwrap().into(), raw }
        });
        let columns = columns.collect();
        let chunks = Table::read_chunks(&bytes, &header)?;
        Ok(Table { bytes, header, columns, chunks, sections: [main, trailer] })
    }

    /// Each chunk goes up to where the next one starts, wherever that stands in the list.
    fn read_chunks(bytes: &[u8], header: &Header) -> Result<Vec<Chunk>> {
        let start = header.chunks_at();
        let list = &bytes[HEADER..HEADER + header.chunks() * 8];
        let mut ends: Vec<usize> = list.chunks_exact(8).map(|chunk| chunk.u32_at(4).unwrap() as usize).collect();
        ends.push(header.chunk_bytes());
        ends.sort_unstable();
        list.chunks_exact(8).map(|chunk| {
            let from = chunk.u32_at(4)? as usize;
            let to = ends.iter().copied().find(|&end| end > from).filter(|&end| end <= header.chunk_bytes()).unwrap_or(from);
            ensure!(from <= header.chunk_bytes(), "a chunk starts past the last one's end");
            Ok(Chunk { id: chunk.u16_at(0)?, flag: chunk.u16_at(2)?, at: start + from..start + to })
        }).collect()
    }

    pub fn chunk(&self, id: u16) -> Option<&[u8]> {
        self.chunks.iter().find(|chunk| chunk.id == id).map(|chunk| &self.bytes[chunk.at.clone()])
    }

    pub fn column(&self, hash: u64) -> Option<usize> {
        self.columns.iter().position(|column| column.hash == hash)
    }

    fn section(&self, column: usize) -> &Section {
        &self.sections[usize::from(column >= self.sections[0].columns.end)]
    }

    /// Where the file's own value of a column stands, if it has one.
    pub fn value(&self, file: usize, column: usize) -> Result<Option<usize>> {
        let section = self.section(column);
        let width = self.header.number_bytes();
        let at = section.numbers + (file * section.columns.len() + column - section.columns.start) * width;
        let number = self.bytes.get(at..at + width).context("a file past the end of the table")?;
        if number.iter().all(|&byte| byte == 0xFF) {
            return Ok(None);
        }
        let number = number.iter().rev().fold(0, |sum, &byte| sum << 8 | byte as usize);
        let column = &self.columns[column];
        let at = section.values + column.from + number * column.width;
        ensure!(at + column.width <= section.end, "a value of file {file} lies past the end of its section");
        Ok(Some(at))
    }

    /// The numbers of the chunk list that the value at `at` leads to.
    pub fn chunk_list(&self, at: usize) -> Result<Vec<u64>> {
        let (from, count) = (at + self.bytes.u32_at(at)? as usize, self.bytes.u16_at(at + 4)?);
        let list = self.bytes.get(from..from + usize::from(count) * 8).context("a list of chunks past the end of the table")?;
        Ok(list.chunks_exact(8).map(|word| word.u64_at(0).unwrap()).collect())
    }

    /// Where the lists of each column lie. This also makes sure that nothing else is between them and that
    /// no value leads elsewhere, so a table that passes can be written anew without losing something.
    pub fn lists(&self) -> Result<Vec<Lists>> {
        let mut all = Vec::new();
        for section in &self.sections {
            let mut found: Vec<(Lists, Vec<Range<usize>>)> = Vec::new();
            let mut values_end = section.values;
            for number in section.columns.clone() {
                let column = &self.columns[number];
                let kind = holds(column.hash).with_context(|| format!("the column {:016X} is not known, and it may point somewhere", column.hash))?;
                let first = section.values + column.from;
                let end = first + column.values * column.width;
                ensure!(end <= section.end, "the values of the column {:016X} go past their section", column.hash);
                values_end = values_end.max(end);
                let spans = self.spans(kind, (first..end).step_by(column.width.max(1)), column)?;
                if let Some(start) = spans.iter().map(|span| span.start).min() {
                    found.push((Lists { column: number, at: start..section.end }, spans));
                }
            }
            found.sort_by_key(|(lists, _)| lists.at.start);
            for next in 1..found.len() {
                found[next - 1].0.at.end = found[next].0.at.start;
            }
            let first = found.first().map_or(section.end, |(lists, _)| lists.at.start);
            let between = self.bytes.get(values_end..first).context("a list among the values")?;
            ensure!(between.iter().all(|&byte| byte == 0), "something stands between the values and their lists");
            for (lists, spans) in found {
                let hash = self.columns[lists.column].hash;
                ensure!(spans.iter().all(|span| lists.at.contains(&span.start) && span.end <= lists.at.end), "a list of the column {hash:016X} stands among another's");
                if holds(hash) == Some(Holds::ChunkList) {
                    // these are written anew, so whatever else is there would be lost
                    let mut here = self.bytes[lists.at.clone()].to_vec();
                    for span in spans {
                        here[span.start - lists.at.start..span.end - lists.at.start].fill(0);
                    }
                    ensure!(here.iter().all(|&byte| byte == 0), "something stands between the lists of chunks");
                } else {
                    all.push(lists);
                }
            }
        }
        Ok(all)
    }

    /// What the values at `values` of a column lead to. Where a list's length is not known, only its start.
    fn spans(&self, kind: Holds, values: impl Iterator<Item = usize>, column: &Column) -> Result<Vec<Range<usize>>> {
        let bytes = &self.bytes[..];
        let lead = match kind {
            Holds::Itself => return Ok(Vec::new()),
            Holds::List(lead) => lead,
            Holds::ChunkList | Holds::Blocks => 0,
        };
        ensure!(column.width == lead + 8, "values of {} bytes in the column {:016X}", column.width, column.hash);
        let mut spans = Vec::new();
        let mut starts = HashSet::new();
        for at in values {
            let start = at + bytes.u32_at(at + lead)? as usize;
            match kind {
                Holds::ChunkList => spans.push(start..start + usize::from(bytes.u16_at(at + 4)?) * 8),
                Holds::Blocks => {
                    ensure!(starts.insert(start), "two values share a list of blocks");
                    let list = start..start + bytes.u32_at(at + 4)? as usize * 12;
                    for block in bytes.get(list.clone()).context("a list of blocks past the end")?.chunks_exact(12) {
                        let from = at + block.u32_at(4)? as usize;
                        spans.push(from..from + block.u32_at(8)? as usize);
                    }
                    spans.push(list);
                }
                _ => spans.push(start..start),
            }
        }
        Ok(spans)
    }
}
