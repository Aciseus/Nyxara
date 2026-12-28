//! A look at an archive that needs nothing to be right: what its header says, whether its table of contents looks encrypted,
//! and everything that is wrong with it. `rpf` opens good archives and has one error for a bad one; this has all it could find out.

use nyxara_core::context::Ctx;
use nyxara_core::rpf::{Archive, Entry, Source, MAGIC};
use nyxara_core::table::{Header, Table, HEADER};
use nyxara_core::{platform, verify};
use serde_json::{json, Value};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// What bytes look like. Compressed ones look the same as encrypted ones: neither has a pattern left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Looks {
    LikelyEncrypted,
    LikelyPlain,
    /// Too few bytes, or something between the two.
    Inconclusive,
}

impl Looks {
    pub fn word(self) -> &'static str {
        match self {
            Looks::LikelyEncrypted => "likely encrypted",
            Looks::LikelyPlain => "likely plain",
            Looks::Inconclusive => "inconclusive",
        }
    }
}

/// How evenly the values of these bytes are spread, in bits a byte: 0 if all are the same, 8 if none is more common.
pub fn entropy(bytes: &[u8]) -> f64 {
    let mut counts = [0u32; 256];
    bytes.iter().for_each(|&byte| counts[usize::from(byte)] += 1);
    let all = bytes.len().max(1) as f64;
    counts.iter().filter(|&&count| count > 0).map(|&count| f64::from(count) / all).map(|part| -part * part.log2()).sum()
}

/// What these bytes look like. A few random bytes are never spread evenly, so they are measured against what as many random
/// ones would have: 8 bits less 255 / (2 n ln 2).
pub fn looks(bytes: &[u8]) -> Looks {
    if bytes.len() < 256 {
        return Looks::Inconclusive;
    }
    let missing = 8.0 - 255.0 / (2.0 * bytes.len() as f64 * std::f64::consts::LN_2) - entropy(bytes);
    if missing < 0.12 { Looks::LikelyEncrypted } else if missing > 0.5 { Looks::LikelyPlain } else { Looks::Inconclusive }
}

/// A number in the header.
pub struct Field {
    pub at: usize,
    pub bytes: usize,
    /// None: nobody knows what it is for.
    pub name: Option<&'static str>,
    pub value: u64,
}

/// The header's 64 bytes: place, length and meaning of each number.
const FIELDS: [(usize, usize, Option<&str>); 19] = [
    (0x00, 4, Some("magic")),
    (0x04, 4, Some("bytes of the table")),
    (0x08, 4, Some("bytes before the trailer")),
    (0x0C, 4, None),                                     // 0 in archives that Nyxara wrote
    (0x10, 8, Some("id")),
    (0x18, 1, Some("zero")),
    (0x19, 1, Some("platform")),
    (0x1A, 2, Some("chunks")),
    (0x1C, 4, Some("bytes of the chunks")),
    (0x20, 2, Some("columns")),
    (0x22, 2, Some("columns in the trailer")),
    (0x24, 4, Some("files")),
    (0x28, 4, None),                                     // archives with the same columns have the same number here
    (0x2C, 1, Some("bytes of a value's number")),
    (0x2D, 1, Some("make")),
    (0x2E, 1, Some("cipher")),
    (0x2F, 1, None),
    (0x30, 4, Some("bytes of the chunks behind the signature")),
    (0x34, 12, None),
];

pub fn fields(header: &Header) -> Vec<Field> {
    FIELDS.iter().map(|&(at, bytes, name)| {
        let value = header.0[at..at + bytes].iter().rev().fold(0u128, |sum, &byte| sum << 8 | u128::from(byte));
        Field { at, bytes, name, value: u64::try_from(value).unwrap_or(u64::MAX) }
    }).collect()
}

/// What cannot be right about a header of an archive with so many bytes.
pub fn mistakes(header: &Header, archive: u64) -> Vec<String> {
    let mut found = Vec::new();
    if !header.0.starts_with(&MAGIC) {
        found.push("it does not start like an archive of GTA VI".to_string());
        return found;
    }
    if platform::by_letter(header.0[0x19]).is_err() {
        found.push(format!("it is for a platform Nyxara does not know (0x{:02X})", header.0[0x19]));
    }
    let (size, trailer) = (header.size(), header.trailer());
    if size < HEADER || size as u64 > archive {
        found.push(format!("its table of contents should have {size} bytes, and the archive has {archive}: it is cut short, or the header is damaged"));
    }
    if trailer < HEADER || trailer > size {
        found.push(format!("the trailer should start at {trailer}, outside of the {size} bytes of the table"));
    }
    if header.trailer_columns() > header.columns() {
        found.push(format!("{} of its {} columns are in the trailer", header.trailer_columns(), header.columns()));
    }
    if ![1, 2, 4].contains(&header.number_bytes()) {
        found.push(format!("a value's number has {} bytes", header.number_bytes()));
    }
    let numbers = header.entries().saturating_mul(header.columns()).saturating_mul(header.number_bytes().max(1));
    if header.chunks_at().saturating_add(header.chunk_bytes()).saturating_add(numbers) > size {
        found.push(format!("{} files with {} columns do not fit a table of {size} bytes", header.entries(), header.columns()));
    }
    if header.cipher() != 0 {
        found.extend(header.first_key().map(|_| ()).and(header.sealed().map(|_| ())).err().map(|why| format!("its encryption: {why:#}")));
    }
    found
}

/// Everything found out about an archive.
pub struct Inspection {
    pub label: String,
    pub bytes: u64,
    /// None: it has not even 64 bytes.
    pub header: Option<Header>,
    /// How the stored table of contents looks behind the header, and its bits a byte.
    pub looks: Looks,
    pub bits: f64,
    /// None: the table of contents cannot be read.
    pub files: Option<Vec<Entry>>,
    /// How many different values each column has, by its hash.
    pub columns: Vec<(u64, usize)>,
    pub problems: Vec<String>,
}

impl Inspection {
    pub fn file(ctx: &Ctx, path: &Path) -> nyxara_core::error::Result<Inspection> {
        let (source, bytes) = nyxara_core::rpf::map(path)?;
        Ok(Inspection::of(ctx, path.file_name().unwrap_or_default().to_string_lossy().into_owned(), 0..bytes, source, path))
    }

    /// The archive, or what should be one, in this part of `source`.
    pub fn of(ctx: &Ctx, label: String, part: Range<u64>, source: Arc<dyn Source>, path: &Path) -> Inspection {
        let bytes = part.end - part.start;
        let mut all = Inspection { label, bytes, header: None, looks: Looks::Inconclusive, bits: 0.0, files: None, columns: Vec::new(), problems: Vec::new() };
        let Some(header) = source.bytes(part.start, HEADER.min(bytes as usize)).ok().and_then(|start| start.try_into().ok()).map(Header) else {
            all.problems.push(format!("it has only {bytes} bytes, and the header alone has {HEADER}"));
            return all;
        };
        all.problems = mistakes(&header, bytes);
        if !header.0.starts_with(&MAGIC) {
            all.header = Some(header);
            return all;
        }
        let room = (header.size() as u64).min(bytes) as usize;
        let stored = source.bytes(part.start, room.max(HEADER)).unwrap_or_default();
        let behind = stored.get(HEADER..).unwrap_or_default();
        (all.looks, all.bits) = (looks(behind), entropy(behind));
        match (header.cipher(), all.looks) {
            (0, Looks::LikelyEncrypted) => all.problems.push("its header says that the table is not encrypted, but it looks as if it is".into()),
            (1.., Looks::LikelyPlain) => all.problems.push("its header says that the table is encrypted, but it looks as if it is not".into()),
            _ => {}
        }
        if all.problems.is_empty() {
            match Archive::inside(&ctx.exe, all.label.clone(), part.clone(), source, path) {
                Ok(archive) => {
                    all.problems.extend(verify::toc(&ctx.names, &archive));
                    all.columns = archive.table(&ctx.exe).map(|table: Table| table.columns.iter().map(|column| (column.hash, column.values)).collect()).unwrap_or_default();
                    all.files = Some(archive.entries);
                }
                Err(why) => all.problems.push(format!("{why:#}")),
            }
        }
        all.header = Some(header);
        all
    }

    pub fn as_json(&self, ctx: &Ctx) -> Value {
        let hex = |number: u64| format!("{number:016x}");
        json!({
            "archive": self.label,
            "bytes": self.bytes,
            "header": self.header.as_ref().map(|header| fields(header).iter().map(|field| json!({
                "at": field.at, "bytes": field.bytes, "name": field.name, "value": field.value,
            })).collect::<Vec<_>>()),
            "table": { "says_encrypted": self.header.as_ref().map(|header| header.cipher() != 0), "looks": self.looks.word(), "bits": (self.bits * 1000.0).round() / 1000.0 },
            "columns": self.columns.iter().map(|&(hash, values)| json!({ "hash": hex(hash), "values": values })).collect::<Vec<_>>(),
            "files": self.files.as_ref().map(Vec::len),
            "entries": self.files.as_ref().map(|files| files.iter().map(|file| entry_json(ctx, file)).collect::<Vec<_>>()),
            "problems": self.problems,
        })
    }
}

/// All that a table of contents says about a file.
pub fn entry_json(ctx: &Ctx, entry: &Entry) -> Value {
    let chunks = &entry.chunks;
    let packed: usize = chunks.iter().map(|chunk| chunk.room()).sum();
    json!({
        "name": ctx.names.get(entry.name),
        "hash": format!("{:016x}", entry.name),
        "joaat": entry.short.map(|hash| format!("{hash:08x}")),
        "type": ctx.ending(entry),
        "size": entry.size,
        "virtual": Some(entry.first).filter(|&first| first > 0),
        "offset": entry.at,
        "stored": entry.stored,
        "encrypted": entry.cipher.is_some(),
        "digest": entry.digest.map(|digest| format!("{digest:016x}")),
        "chunks": chunks.len(),
        "chunk_format": entry.chunk_form,
        "chunk_sizes": chunks.iter().map(|chunk| chunk.unpacked).collect::<Vec<_>>(),
        "chunk_stored": chunks.iter().map(|chunk| [chunk.stored, chunk.zeros, chunk.method.into()]).collect::<Vec<_>>(),
        "lead": if chunks.is_empty() { 0 } else { entry.stored.saturating_sub(packed as u64) },
    })
}

#[cfg(test)]
mod tests {
    use nyxara_core::inspect::*;
    use nyxara_core::testing::{archive, ctx, Folder};

    /// Numbers without a pattern.
    fn noise(count: usize) -> Vec<u8> {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        (0..count).map(|_| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 32) as u8 }).collect()
    }

    #[test]
    fn noise_looks_encrypted_and_text_does_not() {
        for count in [256, 1000, 5000, 100_000] {
            assert_eq!(looks(&noise(count)), Looks::LikelyEncrypted, "{count}");
            assert_eq!(looks(&b"vehicles_cars_sport.rpf "[..].repeat(count / 24 + 11)), Looks::LikelyPlain, "{count}");
        }
        assert_eq!((looks(&noise(255)), looks(&[]), entropy(&[7; 50]), entropy(&(0..=255).collect::<Vec<u8>>())), (Looks::Inconclusive, Looks::Inconclusive, 0.0, 8.0));
    }

    #[test]
    fn the_header_is_all_there() {
        let ends: Vec<usize> = FIELDS.iter().map(|field| field.0 + field.1).collect();
        assert!(FIELDS[0].0 == 0 && ends[..18].iter().eq(FIELDS[1..].iter().map(|field| &field.0)) && ends[18] == HEADER);
    }

    #[test]
    fn damaged_archives_are_described() {
        let (ctx, folder) = (ctx(), Folder::new());
        let good = archive(&ctx, &[("a.txt", b"hello"), ("b.txt", &[5; 3000])]);
        let look = |bytes: &[u8]| Inspection::file(&ctx, &folder.file("x.rpf", bytes)).unwrap();
        let all = look(&good);
        assert_eq!((all.problems, all.files.map(|files| files.len())), (vec![], Some(2)));
        let table = Header(good[..HEADER].try_into().unwrap()).size();
        for (cut, words) in [(10, "only 10 bytes"), (table - 1, "cut short")] {
            let all = look(&good[..cut]);
            assert!(all.files.is_none() && all.problems[0].contains(words), "{:?}", all.problems);
        }
        for (at, byte, words) in [(0, 0, "does not start"), (0x19, 7, "platform"), (0x0B, 9, "trailer"), (0x22, 200, "columns are in"), (0x2C, 3, "number has 3"), (0x26, 9, "do not fit"), (0x2E, 8, "its encryption")] {
            let mut bad = good.clone();
            bad[at] = byte;
            let all = look(&bad);
            assert!(all.files.is_none() && all.problems.iter().any(|problem| problem.contains(words)), "{words}: {:?}", all.problems);
            assert_eq!(all.as_json(&ctx)["entries"], Value::Null);
        }
        // a file past the end is seen, though the archive opens
        let mut short = good.clone();
        short.truncate(good.len() - 0x100);
        let all = look(&short);
        assert!(all.files.is_some() && all.problems.iter().any(|problem| problem.contains("past the end")));
        assert_eq!(all.as_json(&ctx)["header"].as_array().unwrap().len(), FIELDS.len());
    }
}
