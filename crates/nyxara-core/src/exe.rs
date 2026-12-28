//! What Nyxara needs from the player's own copy of the game's program, read each time and stored nowhere:
//! the keys of the archives, the tables their cipher works with, and the endings of the file types.
//!
//! Nothing is looked for at a fixed address. Everything lies in the program's read-only data (`Image`) and
//! is known by its shape, so another version of the game works as long as the shapes stay:
//!
//! - A key's record is three words: its number and kind, the address of the key and its length.
//! - The cipher's tables come in sets, each opening with 16 rows that hold every byte once.
//! - The endings are lists of addresses of short words, known by the first word.
//!
//! The program has more sets of tables than are needed. Which one decrypts shows with the first archive
//! opened, and which one encrypts with the first encrypted file read: only the right one makes sense of it.

use nyxara_core::bytes::Numbers;
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::platform::{self, Platform, PLATFORMS, XBOX_SERIES};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The two kinds of keys: for tables of contents, and for files.
pub const FOR_TABLES: u32 = 0x4E3B_9B8E;
pub const FOR_FILES: u32 = 0x2718_CE5D;

/// The key every archive of the game needs first.
const MAIN_KEY: u32 = 0x1000_0001;
/// A key's length: its kind, 60 words, 16 tables of 256 bytes.
const KEY_BYTES: usize = 4 + 60 * 4 + 16 * 256;
/// A table set: 16 tables of 256 bytes, then 16 of 256 words.
const INPUT_BYTES: usize = 16 * 256;
const SET_BYTES: usize = INPUT_BYTES + 16 * 256 * 4;

/// The tables for one direction of the cipher.
pub struct TableSet {
    pub input: [[u8; 256]; 16],
    pub mix: Vec<[u32; 256]>,
}

pub struct Key {
    pub kind: u32,
    pub words: [u32; 60],
    pub output: Vec<[u8; 256]>,
}

/// The public half of a key that archives are signed with, both numbers from the highest byte down.
pub struct Rsa {
    pub modulus: Vec<u8>,
    pub exponent: Vec<u8>,
}

/// The program's read-only data and the address it is loaded at.
struct Image {
    start: u64,
    bytes: Vec<u8>,
}

impl Image {
    fn read(mut program: impl Read + Seek) -> Result<Image> {
        let mut head = Vec::new();
        program.by_ref().take(0x1000).read_to_end(&mut head)?;
        let at = if head.starts_with(b"MZ") { head.u32_at(0x3C)? as usize } else { 0 };
        ensure!(at != 0 && head.get(at..at + 4) == Some(b"PE\0\0"), "not a Windows program");
        let (sections, optional) = (head.u16_at(at + 6)?, head.u16_at(at + 20)?);
        let base = head.u64_at(at + 48)?;
        let list = head.get(at + 24 + optional as usize..).context("no list of sections")?;
        let section = list.chunks_exact(40).take(sections.into()).find(|section| section.starts_with(b".rdata")).context("no read-only data")?;
        let [in_memory, address, in_file, place] = [8, 12, 16, 20].map(|at| section.u32_at(at).unwrap());
        program.seek(SeekFrom::Start(place.into()))?;
        let mut bytes = Vec::with_capacity(in_file.max(in_memory) as usize);
        let got = program.take(in_file.into()).read_to_end(&mut bytes)?;
        ensure!(got == in_file as usize, "the file is cut short");
        bytes.resize(bytes.capacity(), 0);
        Ok(Image { start: base + u64::from(address), bytes })
    }

    fn at(&self, address: u64, len: usize) -> Option<&[u8]> {
        let from = usize::try_from(address.checked_sub(self.start)?).ok()?;
        self.bytes.get(from..from.checked_add(len)?)
    }

    /// The list of `count` addresses of words whose first word is `first`, among those that `right` takes.
    fn words(&self, first: &str, count: usize, letters: RangeInclusive<usize>, right: impl Fn(&[String]) -> bool) -> Option<Vec<String>> {
        let word = |address: &[u8]| {
            let text = self.at(u64::from_le_bytes(address.try_into().unwrap()), letters.end() + 2)?;
            let len = text.iter().position(|&letter| letter == 0).filter(|len| letters.contains(len))?;
            Some(String::from_utf8_lossy(&text[..len]).into_owned())
        };
        let lists = (0..self.bytes.len().saturating_sub(count * 8)).step_by(8).map(|at| self.bytes[at..at + count * 8].chunks_exact(8));
        lists.filter(|list| list.clone().next().and_then(word).is_some_and(|found| found == first))
            .filter_map(|list| list.map(word).collect::<Option<Vec<_>>>())
            .find(|words| right(words))
    }

    /// The keys of both kinds and the keys of signatures, each by its number.
    fn keys(&self) -> (HashMap<u32, Key>, HashMap<u32, Rsa>) {
        let (mut keys, mut signers) = (HashMap::new(), HashMap::new());
        for record in (0..self.bytes.len().saturating_sub(23)).step_by(8).map(|at| &self.bytes[at..at + 24]) {
            // in the first word: 24 empty bits, the record's sort, the key's number
            let sort = match record[..4] {
                [0, 0, 0, sort @ (2 | 5)] => sort,
                _ => continue,
            };
            let [number, address, len] = [record.u32_at(4).unwrap().into(), record.u64_at(8).unwrap(), record.u64_at(16).unwrap()];
            let Some(found) = usize::try_from(len).ok().filter(|len| *len <= KEY_BYTES).and_then(|len| self.at(address, len)) else { continue };
            if sort == 5 {
                signers.extend(signer(found).map(|key| (number as u32, key)));
            } else if found.len() == KEY_BYTES {
                let kind = found.u32_at(0).unwrap();
                if [FOR_TABLES, FOR_FILES].contains(&kind) {
                    let (words, output) = found[4..].split_at(60 * 4);
                    let key = Key { kind, words: std::array::from_fn(|n| words.u32_at(n * 4).unwrap()), output: output.chunks_exact(256).map(|table| table.try_into().unwrap()).collect() };
                    keys.insert(number as u32, key);
                }
            }
        }
        (keys, signers)
    }

    /// Where the sets of tables start.
    fn sets(&self) -> Vec<usize> {
        let mut sets = Vec::new();
        let mut at = 0;
        while at + SET_BYTES <= self.bytes.len() {
            let found = self.bytes[at..at + INPUT_BYTES].chunks_exact(256).all(every_byte_once);
            if found {
                sets.push(at);
            }
            at += if found { INPUT_BYTES } else { 16 };
        }
        sets
    }

    fn set(&self, at: usize) -> TableSet {
        let (input, mix) = self.bytes[at..at + SET_BYTES].split_at(INPUT_BYTES);
        TableSet {
            input: std::array::from_fn(|n| input[n * 256..][..256].try_into().unwrap()),
            mix: mix.chunks_exact(1024).map(|table| std::array::from_fn(|n| table.u32_at(n * 4).unwrap())).collect(),
        }
    }
}

fn every_byte_once(row: &[u8]) -> bool {
    let mut seen = [false; 256];
    row.iter().all(|&byte| !std::mem::replace(&mut seen[byte as usize], true))
}

/// The two numbers of a public key as such files hold it (DER): the first long number and the next one.
fn signer(file: &[u8]) -> Option<Rsa> {
    /// The number that `file` starts with, and what follows it.
    fn number(file: &[u8]) -> Option<(Vec<u8>, &[u8])> {
        let (&[2, first], rest) = file.split_first_chunk()? else { return None };
        // a length from 128 on is written in as many bytes as the first says
        let (more, len) = if first < 0x80 { (0, first.into()) } else { (first as usize & 0x7F, 0) };
        let len = rest.get(..more).filter(|_| more <= 2)?.iter().fold(len, |len: usize, &byte| len << 8 | byte as usize);
        let (number, rest) = rest[more..].split_at_checked(len)?;
        Some((number.strip_prefix(&[0]).unwrap_or(number).to_vec(), rest))
    }
    if file.first() != Some(&0x30) || !(128..=1024).contains(&file.len()) {
        return None;
    }
    let long = file.windows(4).position(|w| w[..2] == [2, 0x82] && u16::from_be_bytes([w[2], w[3]]) > 128)?;
    let (modulus, rest) = number(&file[long..])?;
    let (exponent, _) = number(rest)?;
    (modulus.len() >= 128).then_some(Rsa { modulus, exponent })
}

pub struct Exe {
    image: Image,
    sets: Vec<usize>,
    decrypting: OnceLock<TableSet>,
    encrypting: OnceLock<TableSet>,
    /// what the first block of a table of contents is mixed with, for each cipher type met
    starts: Mutex<HashMap<u8, [u8; 16]>>,
    keys: HashMap<u32, Key>,
    signers: HashMap<u32, Rsa>,
    endings: Vec<String>,
    pub platform: &'static Platform,
}

impl Exe {
    pub fn load(path: &Path) -> Result<Exe> {
        let program = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        Image::read(program).and_then(Exe::new).with_context(|| format!("reading {}", path.display()))
    }

    fn new(image: Image) -> Result<Exe> {
        const NO_GAME: &str = "is this the program of GTA VI?";
        let mut endings = image.words("rpf", 19, 2..=6, |_| true).with_context(|| format!("no list of file types found: {NO_GAME}"))?;
        // the first letter of a resource's ending names the platform; the second list, for the types from
        // 64 on, is there once for each platform
        let letter = endings[1].as_bytes()[0];
        if let Some(more) = image.words("mrf", 52, 2..=10, |words| words[9].as_bytes()[0] == letter) {
            endings.resize(64, String::new());
            endings.extend(more);
        }
        let platform = platform::by_letter(letter).with_context(|| format!("file type 1 ends in .{}", endings[1]))?;
        let (keys, signers) = image.keys();
        ensure!(keys.contains_key(&MAIN_KEY), "no keys for archives found: {NO_GAME}");
        let sets = image.sets();
        ensure!(sets.len() > 1, "no cipher tables found: {NO_GAME}");
        Ok(Exe { image, sets, keys, signers, endings, platform, ..Exe::empty() })
    }

    /// The game's program in the folder of `start`, or in one above it.
    pub fn find(start: &Path) -> Result<PathBuf> {
        let folders = start.ancestors().skip(usize::from(!start.is_dir()));
        let mut programs = folders.flat_map(|folder| PLATFORMS.iter().map(move |platform| folder.join(platform.program)));
        programs.find(|program| program.is_file()).with_context(|| {
            let names = PLATFORMS.map(|platform| platform.program).join(" or ");
            format!("{names} not found in {} or a folder above it: choose something inside the game folder, or pass --exe <path to the program>", start.display())
        })
    }

    /// The tables that decrypt.
    pub fn decrypting(&self) -> &TableSet {
        self.decrypting.get_or_init(|| self.image.set(self.sets[0]))
    }

    /// The tables that encrypt. Until a file has shown which they are (`encrypting_is`), those that stood
    /// at this distance from the decrypting ones in the first version of the game.
    pub fn encrypting(&self) -> &TableSet {
        self.encrypting.get_or_init(|| {
            let input = &self.decrypting().input;
            let here = self.sets.iter().position(|&at| self.image.set(at).input == *input).unwrap_or(0);
            let usual = self.sets.iter().find(|&&at| at == self.sets[here] + 0xA000);
            self.image.set(*usual.unwrap_or(&self.sets[(here + 1) % self.sets.len()]))
        })
    }

    /// Takes the first tables that `right` finds to be the encrypting ones, unless they are known.
    pub fn encrypting_is(&self, right: impl Fn(&TableSet) -> bool) {
        if self.encrypting.get().is_none() {
            if let Some(tables) = self.sets.iter().map(|&at| self.image.set(at)).find(right) {
                let _ = self.encrypting.set(tables);
            }
        }
    }

    /// What the first block of a table of contents of cipher type `ty` is mixed with. `block` is such a
    /// first block as stored: decrypted and mixed with the right 16 bytes of the program, it is the start
    /// of a list of chunks. The first time, this also shows which tables decrypt.
    pub fn first_mix(&self, ty: u8, key: &Key, block: &[u8; 16]) -> Result<[u8; 16]> {
        let mut starts = self.starts.lock().unwrap();
        if let Some(known) = starts.get(&ty) {
            return Ok(*known);
        }
        let search = |tables: &TableSet| {
            let mut plain = *block;
            nyxara_core::crypto::cbc_decrypt(tables, key, &[0; 16], &mut plain);
            let plain = u128::from_le_bytes(plain);
            let all = self.image.bytes.chunks_exact(16).map(|mix| u128::from_le_bytes(mix.try_into().unwrap()));
            all.map(|mix| (mix, plain ^ mix)).find(|(_, start)| list_of_chunks(*start)).map(|(mix, _)| mix.to_le_bytes())
        };
        let found = match self.decrypting.get() {
            Some(tables) => search(tables),
            None => self.sets.iter().map(|&at| self.image.set(at)).find_map(|tables| {
                let mix = search(&tables)?;
                let _ = self.decrypting.set(tables);
                Some(mix)
            }),
        };
        let mix = found.with_context(|| format!("the program does not decrypt tables of contents of type {ty}"))?;
        starts.insert(ty, mix);
        Ok(mix)
    }

    pub fn key(&self, number: u32, kind: u32) -> Result<&Key> {
        match self.keys.get(&number) {
            Some(key) if key.kind == kind => Ok(key),
            Some(_) => bail!("key {number:08X} of the program is for something else"),
            None => bail!("the program has no key {number:08X}"),
        }
    }

    /// The key that signatures with this key number are checked with.
    pub fn signer(&self, number: u32) -> Option<&Rsa> {
        self.signers.get(&number)
    }

    /// The ending of file type `ty`, without the dot, if the program names one.
    pub fn ext(&self, ty: u8) -> Option<&str> {
        self.endings.get(usize::from(ty)).map(String::as_str).filter(|ending| !ending.is_empty())
    }

    /// Without keys and tables: enough for archives that are not encrypted (for tests).
    #[doc(hidden)]
    pub fn empty() -> Exe {
        Exe {
            image: Image { start: 0, bytes: Vec::new() },
            sets: Vec::new(),
            decrypting: OnceLock::new(),
            encrypting: OnceLock::new(),
            starts: Mutex::default(),
            keys: HashMap::new(),
            signers: HashMap::new(),
            endings: Vec::new(),
            platform: &XBOX_SERIES,
        }
    }

    /// `empty`, but with these endings for the file types from 0 on (for tests).
    #[doc(hidden)]
    pub fn with_exts(endings: &[&str]) -> Exe {
        Exe { endings: endings.iter().map(|ending| ending.to_string()).collect(), ..Exe::empty() }
    }
}

/// Whether these 16 bytes start a list of chunks: number, nothing, place 0; number, nothing, place.
fn list_of_chunks(start: u128) -> bool {
    let (first, second) = (start as u64, (start >> 64) as u64);
    let place = second >> 32;
    let number = |word: u64| (1..=32).contains(&(word as u32));
    number(first) && first >> 32 == 0 && number(second) && place != 0 && place < 0x1000 && place % 8 == 0
}

#[cfg(test)]
mod tests {
    use nyxara_core::exe::*;

    /// A made-up program: read-only data from 0x140001000 on.
    fn program(data: &[u8]) -> Vec<u8> {
        let mut file = vec![0; 0x400];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"MZ");
        put(0x3C, &[0x80]);
        put(0x80, b"PE\0\0");
        put(0x86, &[2]);
        put(0x94, &[0xF0]);
        put(0xB0, &0x1_4000_0000u64.to_le_bytes());
        put(0x188, b".text");
        put(0x1B0, b".rdata");
        for (at, number) in [(0x1B8, data.len() as u32 + 16), (0x1BC, 0x1000), (0x1C0, data.len() as u32), (0x1C4, 0x400)] {
            put(at, &number.to_le_bytes());
        }
        file.extend(data);
        file
    }

    #[test]
    fn a_program_is_read_by_shape() {
        const START: u64 = 0x1_4000_1000;
        let mut data = vec![0; 64];
        let mut add = |bytes: &[u8]| { let at = data.len(); data.extend(bytes); data.resize(data.len().next_multiple_of(16), 0); START + at as u64 };
        // two sets of tables, a key, a public key, and the words
        let set = |by: u8| (0..SET_BYTES).map(|n| if n < INPUT_BYTES { (n as u8).wrapping_mul(by) } else { by }).collect::<Vec<u8>>();
        add(&set(3));
        add(&set(5));
        let key = add(&[&FOR_TABLES.to_le_bytes()[..], &[7; KEY_BYTES - 4]].concat());
        let public = [&[0x30, 0x82, 1, 10, 2, 0x82, 0, 0x81, 0][..], &[0xC1; 128], &[2, 3, 1, 0, 1]].concat();
        let public_at = add(&public);
        let words: Vec<u64> = (0..19).map(|n| add(if n == 0 { b"rpf\0" } else { b"zab\0" })).collect();
        add(&words.iter().flat_map(|at| at.to_le_bytes()).collect::<Vec<u8>>());
        for (sort, number, at, len) in [(2u8, MAIN_KEY, key, KEY_BYTES), (5, 9, public_at, public.len())] {
            add(&[&[0, 0, 0, sort][..], &number.to_le_bytes(), &at.to_le_bytes(), &(len as u64).to_le_bytes()].concat());
        }
        data.resize(data.len() + SET_BYTES, 0);
        let read = |file: Vec<u8>| Image::read(std::io::Cursor::new(file)).and_then(Exe::new);
        let exe = read(program(&data)).unwrap();
        assert_eq!((exe.ext(0), exe.ext(1), exe.ext(19), exe.platform.name), (Some("rpf"), Some("zab"), None, "Xbox Series"));
        assert_eq!(exe.sets, [64, 64 + SET_BYTES]);
        assert_eq!(exe.key(MAIN_KEY, FOR_TABLES).unwrap().words, [0x0707_0707; 60]);
        assert!(exe.key(MAIN_KEY, FOR_FILES).is_err() && exe.key(5, FOR_TABLES).is_err());
        let signer = exe.signer(9).unwrap();
        assert_eq!((&signer.modulus[..], &signer.exponent[..]), (&[0xC1; 128][..], &[1, 0, 1][..]));
        // no program, and one without the words
        assert!(read(b"MZ, but no more than that".to_vec()).is_err());
        assert!(format!("{:#}", read(program(&[1; 4096])).err().unwrap()).contains("GTA VI"));
    }

    /// The player's own program (NYXARA_GAME_DIR).
    #[test]
    fn the_games_program_has_everything() {
        let Ok(game) = std::env::var("NYXARA_GAME_DIR") else { return };
        let exe = Exe::load(&Exe::find(Path::new(&game)).unwrap()).unwrap();
        assert_eq!([0, 1, 18, 19, 64, 73, 74].map(|ty| exe.ext(ty)), [Some("rpf"), Some("zmf"), Some("zvert"), None, Some("mrf"), Some("zmap"), Some("ztyp")]);
        assert_eq!(exe.signer(1).map(|key| key.modulus.len()), Some(256));
        assert!(exe.key(MAIN_KEY, FOR_TABLES).is_ok() && exe.keys.values().any(|key| key.kind == FOR_FILES));
    }
}
