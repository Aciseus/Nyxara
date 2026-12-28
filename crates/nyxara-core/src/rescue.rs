//! Gets files out of an archive whose table of contents is damaged. What is compressed gives itself away: a file is a row of
//! chunks, each starts at a multiple of 16 and is zlib, and a resource has 16 zeros before its chunks. Encrypted files and
//! those that are not compressed stay lost, and so do the names of files that do not say their own.
//!
//! An archive that opens has all of this in its table, so nothing else in Nyxara guesses like this.

use flate2::{Decompress, FlushDecompress, Status};
use nyxara_core::error::Result;
use nyxara_core::resource::{self, Resource};
use nyxara_core::rpf::MAGIC;
use rayon::prelude::*;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

/// How much one thread looks through before it takes the next part.
const PART: usize = 64 << 20;
/// Everything in an archive starts at a multiple of this.
const STEP: usize = 16;
/// Chunks of files are at most this large, those of resources can be larger.
const SMALL: usize = 0x1_0000;
/// No chunk of a resource unpacks to more.
const LARGEST: usize = 64 << 20;

/// A file that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Rescued {
    /// The bytes of the archive that it takes, from its first chunk on.
    pub at: Range<usize>,
    /// Where each chunk ends in its contents.
    pub ends: Vec<usize>,
    /// It has the 16 zeros before it.
    pub resource: bool,
}

/// Its contents, and what they say about the file.
pub struct Contents {
    pub bytes: Vec<u8>,
    /// How many of them are the first block, 0 if it is no resource or its addresses do not say.
    pub first: usize,
    pub name: Option<String>,
    /// The ending of its type, where its name or its start says it.
    pub ending: Option<String>,
    /// Bytes its addresses lead to that were not found, for example of a chunk that is not compressed.
    pub missing: usize,
}

/// One zlib chunk at the start of `bytes`: how many it takes, and what is in it if that is wanted.
fn chunk(bytes: &[u8], mut keep: Option<&mut Vec<u8>>) -> Option<(usize, usize)> {
    let starts = matches!(bytes, [0x78, next, ..] if (0x7800 + u32::from(*next)) % 31 == 0 && next & 0x20 == 0);
    if !starts {
        return None;
    }
    let mut room = [0; 1 << 15];
    let mut state = Decompress::new(true);
    loop {
        let (before, came) = (state.total_in(), state.total_out());
        let end = state.decompress(&bytes[before as usize..], &mut room, FlushDecompress::None).ok()?;
        let new = (state.total_out() - came) as usize;
        if let Some(keep) = &mut keep { keep.extend(&room[..new]); }
        let size = state.total_out() as usize;
        match end {
            Status::StreamEnd => return (size > 0).then_some((state.total_in() as usize, size)),
            _ if size > LARGEST || (new == 0 && state.total_in() == before) => return None,
            _ => {}
        }
    }
}

/// The file whose first chunk starts at `at`.
fn file(bytes: &[u8], at: usize) -> Option<Rescued> {
    let resource = at >= STEP && bytes[at - STEP..at] == [0; STEP];
    let (mut end, mut size, mut ends, mut odd) = (at, 0, Vec::new(), 0);
    while let Some((taken, unpacked)) = bytes.get(end..).and_then(|rest| chunk(rest, None)) {
        let next = (end + taken).next_multiple_of(STEP).min(bytes.len());
        if bytes[end + taken..next].iter().any(|&byte| byte != 0) {
            break;                                       // what fills a chunk up to 16 bytes is zeros
        }
        (end, size) = (next, size + unpacked);
        ends.push(size);
        // each block of a resource ends with a chunk that is not whole, if it is not even; other files have one block
        odd += usize::from(unpacked % SMALL != 0);
        if odd == if resource { 2 } else { 1 } { break }
    }
    (!ends.is_empty()).then_some(Rescued { at: at..end, ends, resource })
}

/// All files in the bytes of an archive, in their order. `progress` hears how many bytes are done, now and then.
pub fn scan(bytes: &[u8], progress: &(dyn Fn(u64) + Sync)) -> Vec<Rescued> {
    let done = AtomicU64::new(0);
    let parts: Vec<Vec<Rescued>> = (0..bytes.len().div_ceil(PART)).into_par_iter().map(|part| {
        let (mut at, end, mut found) = (part * PART, ((part + 1) * PART).min(bytes.len()), Vec::new());
        while at < end {
            match file(bytes, at) {
                Some(one) => { at = one.at.end; found.push(one); }
                None => at += STEP,
            }
        }
        progress(done.fetch_add((end - part * PART) as u64, Ordering::Relaxed) + (end - part * PART) as u64);
        found
    }).collect();
    // a part can start in the middle of a file that the part before it has whole
    let mut all: Vec<Rescued> = Vec::new();
    for one in parts.into_iter().flatten() {
        if all.last().is_none_or(|last| one.at.start >= last.at.end) { all.push(one); }
    }
    all
}

impl Rescued {
    pub fn read(&self, archive: &[u8]) -> Result<Contents> {
        let mut bytes = Vec::with_capacity(self.ends.last().copied().unwrap_or(0));
        let mut at = self.at.start;
        for _ in &self.ends {
            let (taken, _) = chunk(&archive[at..], Some(&mut bytes)).ok_or_else(|| nyxara_core::error::anyhow!("the archive is another one now"))?;
            at = (at + taken).next_multiple_of(STEP);
        }
        let mut contents = Contents { first: 0, name: None, ending: None, missing: 0, bytes };
        if self.resource {
            self.explain(archive, &mut contents);
        } else {
            contents.ending = ending(&contents.bytes).map(str::to_string);
        }
        Ok(contents)
    }

    fn explain(&self, archive: &[u8], contents: &mut Contents) {
        if let Some(first) = resource::first_block(&contents.bytes, self.ends.iter().copied()) {
            contents.first = first;
        } else if let Some((first, wanted)) = self.reach(&contents.bytes) {
            // a chunk that would not get smaller is stored as it is. It follows the others, and nothing says how long it is but the addresses
            let have = contents.bytes.len();
            let tail = archive.get(self.at.end..self.at.end + (first + wanted - have).next_multiple_of(STEP));
            let good = tail.filter(|tail| chunk(tail, None).is_none() && tail.iter().any(|&byte| byte != 0));
            match good {
                Some(tail) => contents.bytes.extend(tail),
                None => contents.missing = first + wanted - have,
            }
            contents.first = first;
        }
        let resource = Resource::new(&contents.bytes, if contents.first > 0 { contents.first } else { contents.bytes.len() });
        if let Some((name, kind)) = resource.own_name() {
            (contents.name, contents.ending) = (Some(name.to_string()), Some(format!("z{kind}")));
        }
    }

    /// Where the first block ends, and how far its addresses go into the second one, if they go past what was found.
    fn reach(&self, bytes: &[u8]) -> Option<(usize, usize)> {
        self.ends.iter().find_map(|&end| {
            let block = Resource::new(&bytes[..end], end);
            let words = || (0..end / 8).filter_map(|number| resource::value::<u64>(bytes, number * 8));
            let all_near = (0..end / 8).any(|number| block.near(number * 8).is_some()) && words().all(|word| !(0x5000_0000 + end as u64..0x6000_0000).contains(&word));
            let far = words().filter(|word| (0x6000_0000..0x7000_0000).contains(word)).max().map_or(0, |word| (word - 0x6000_0000) as usize + 1);
            (all_near && end + far > bytes.len()).then_some((end, far))
        })
    }

    /// The chunks as the table of contents would describe them.
    pub fn chunks(&self) -> usize {
        self.ends.len()
    }
}

/// The ending that suits these contents, for a file whose name and type are not known.
pub fn ending(contents: &[u8]) -> Option<&'static str> {
    let text = contents.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(contents);
    let known: [(&[u8], &str); 9] = [(&MAGIC, "rpf"), (b"PSIN", "pso"), (b"RBF0", "rbf"), (b"SGD5", "sgd"), (b"KB2", "bk2"), (b"DDS ", "dds"), (b"\x89PNG", "png"), (b"PAMH", "hmap"), (b"<", "xml")];
    known.iter().find(|(start, _)| text.starts_with(start)).map(|known| known.1)
}

#[cfg(test)]
mod tests {
    use flate2::write::ZlibEncoder;
    use nyxara_core::rescue::*;
    use nyxara_core::resource::making::Put;
    use nyxara_core::rpf::{Archive, Chunk};
    use nyxara_core::testing::{archive, ctx, Folder};
    use std::io::Write;

    fn packed(bytes: &[u8]) -> Vec<u8> {
        let mut out = ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        out.write_all(bytes).unwrap();
        let mut out = out.finish().unwrap();
        out.resize(out.len().next_multiple_of(16), 0);
        out
    }

    fn resource() -> Vec<u8> {
        let mut bytes = vec![0; 0x1_2000];
        bytes.put(0x40, b"picador.#ft\0");
        bytes.put_address(8, 0x40);
        bytes.put_address(16, 0x1_1000);
        bytes.put(24, 0x6000_0100u64.to_le_bytes());
        bytes.extend((0..0x400u32).flat_map(|number| (number % 7).to_le_bytes()));
        bytes
    }

    #[test]
    fn files_are_found_without_a_table() {
        let resource = resource();
        let text = b"<a>hello</a>".repeat(9000);
        // damaged header, a resource of three chunks, a file of two, and something that is no file
        let mut bytes = vec![0xAB; 0x230];
        let start = |bytes: &Vec<u8>| bytes.len();
        bytes.extend([0; 16]);
        let first = start(&bytes);
        for piece in [&resource[..0x1_0000], &resource[0x1_0000..0x1_2000], &resource[0x1_2000..]] { bytes.extend(packed(piece)); }
        let end = bytes.len();
        bytes.extend([0x11; 48]);
        let second = start(&bytes);
        for piece in text.chunks(0x1_0000) { bytes.extend(packed(piece)); }
        bytes.extend(b"\x78\x9Cnothing");
        let found = scan(&bytes, &|_| ());
        assert_eq!(found.iter().map(|one| (one.at.start, one.resource, one.chunks())).collect::<Vec<_>>(), [(first, true, 3), (second, false, 2)]);
        assert_eq!(found[0].at.end, end);
        let one = found[0].read(&bytes).unwrap();
        assert_eq!((one.name.as_deref(), one.ending.as_deref(), one.first, one.missing), (Some("picador"), Some("zft"), 0x1_2000, 0));
        assert!(one.bytes == resource);
        let two = found[1].read(&bytes).unwrap();
        assert!(two.bytes == text && two.ending == Some("xml".into()) && two.name.is_none());
    }

    /// The last chunk of a resource can be stored as it is.
    #[test]
    fn a_chunk_that_is_not_compressed_is_taken_too() {
        let mut resource = resource();
        resource.put(24, 0x6000_03FFu64.to_le_bytes());
        resource.truncate(0x1_2000);
        let tail: Vec<u8> = (0..0x400u32).map(|number| (number * number >> 3) as u8 | 1).collect();
        let mut bytes = vec![0; 16];
        for piece in [&resource[..0x1_0000], &resource[0x1_0000..]] { bytes.extend(packed(piece)); }
        let lost = bytes.clone();
        bytes.extend(&tail);
        let read = |bytes: &[u8]| scan(bytes, &|_| ())[0].read(bytes).unwrap();
        let one = read(&bytes);
        assert_eq!((one.first, one.missing, one.bytes.len()), (0x1_2000, 0, 0x1_2400));
        assert!(one.bytes[0x1_2000..] == tail);
        assert_eq!((read(&lost).missing, read(&lost).bytes.len()), (0x400, 0x1_2000));
    }

    /// The same archive with and without its table: what is compressed is the same.
    #[test]
    fn an_archive_gives_the_same_files() {
        let (ctx, folder) = (ctx(), Folder::new());
        let long = b"Vice City ".repeat(20_000);
        let made = archive(&ctx, &[("a.txt", &long), ("b.txt", &b"more ".repeat(500))]);
        let opened = Archive::open(&ctx.exe, &folder.file("a.rpf", &made)).unwrap();
        let mut wanted: Vec<Vec<u8>> = opened.entries.iter().filter(|entry| entry.chunks.iter().all(|chunk| chunk.method == Chunk::ZLIB) && !entry.chunks.is_empty()).map(|entry| opened.read(&ctx.exe, entry).unwrap()).collect();
        let mut broken = made.clone();
        broken[..0x200].fill(0xCD);
        let mut got: Vec<Vec<u8>> = scan(&broken, &|_| ()).iter().map(|one| one.read(&broken).unwrap().bytes).collect();
        wanted.sort();
        got.sort();
        assert!(wanted == got, "{} and {}", wanted.len(), got.len());
        assert!(scan(&[], &|_| ()).is_empty() && scan(&[0x78], &|_| ()).is_empty());
    }
}
