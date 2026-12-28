//! A look at the files that a mod brings, without running any of them: does it reach for the internet or for passwords, is it packed?

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::places::contains;
use nyxara_manager::util::{read_json, sha256_file, write_json};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const BINARIES: [&str; 2] = [".dll", ".asi"];
pub const SCRIPTS: [&str; 7] = [".lua", ".cs", ".js", ".py", ".ps1", ".bat", ".cmd"];
const NETWORK_IMPORTS: [&str; 10] = ["ws2_32.dll", "wininet.dll", "winhttp.dll", "urlmon.dll", "dnsapi.dll", "internetopen", "internetconnect", "httpopenrequest", "wsastartup", "urldownloadtofile"];
const NETWORK_WORDS: [&[u8]; 7] = [b"ws2_32.dll", b"wininet.dll", b"winhttp.dll", b"internetopen", b"internetconnect", b"wsastartup", b"httpopenrequest"];
const SECRET_WORDS: [&[u8]; 6] = [b"login data", b"cookies", b"credential", b"local state", b"keylog", b"passwords"];
const PACKER_WORDS: [&[u8]; 5] = [b"upx0", b"upx1", b"mpress", b"aspack", b"themida"];

pub fn runs(ending: &str) -> bool {
    BINARIES.contains(&ending) || SCRIPTS.contains(&ending)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub badge: String,
    pub details: String,
}

impl Verdict {
    pub fn new(badge: &str, details: &str) -> Self {
        Self { badge: badge.into(), details: details.into() }
    }
}

/// Files the user trusts or has blocked, by their SHA-256, in `known_hashes.json`.
pub struct HashRegistry {
    trusted: HashMap<String, String>,
    blocked: HashMap<String, String>,
}

impl HashRegistry {
    pub fn open(path: &Path) -> Result<Self> {
        if !path.exists() {
            write_json(path, &json!({"trusted": {}, "blocked": {}}))?;
        }
        let data: Value = read_json(path).ok_or_else(|| anyhow!("Could not read hash registry {}", path.display()))?;
        let part = |name: &str| -> Result<HashMap<String, String>> {
            let Some(all) = data.get(name) else { return Ok(HashMap::new()) };
            let all: HashMap<String, String> = serde_json::from_value(all.clone()).map_err(|_| anyhow!("Hash registry '{name}' must be an object of SHA-256 hashes"))?;
            all.into_iter().map(|(digest, note)| {
                let digest = digest.to_lowercase();
                if !nyxara_manager::pattern!("^[0-9a-f]{64}$").is_match(&digest) {
                    bail!("Invalid SHA-256 in {name} hash registry: '{digest}'");
                }
                Ok((digest, note))
            }).collect()
        };
        Ok(Self { trusted: part("trusted")?, blocked: part("blocked")? })
    }
}

fn number(data: &[u8], at: usize, bytes: usize) -> u64 {
    data.get(at..at + bytes).map_or(0, |part| part.iter().rev().fold(0, |sum, &byte| sum << 8 | byte as u64))
}

struct Program {
    file: File,
    sections: Vec<[u64; 4]>,
    headers: u64,
}

impl Program {
    fn read(&mut self, at: u64, most: usize) -> Vec<u8> {
        let mut data = Vec::new();
        if self.file.seek(SeekFrom::Start(at)).is_ok() {
            let _ = (&mut self.file).take(most as u64).read_to_end(&mut data);
        }
        data
    }

    fn word(&mut self, at: u64) -> String {
        let data = self.read(at, 512);
        data.split(|&byte| byte == 0).next().unwrap_or(&[]).iter().filter(|byte| byte.is_ascii()).map(|&byte| byte.to_ascii_lowercase() as char).collect()
    }

    /// Where something lies in the file that Windows would load at this address.
    fn place(&self, address: u64) -> Option<u64> {
        self.sections.iter().find_map(|&[start, extent, raw, offset]| address.checked_sub(start).filter(|&by| by < extent && by < raw).map(|by| offset + by))
            .or_else(|| (address < self.headers).then_some(address))
    }
}

/// The DLLs and functions that a program asks Windows for, in small letters. Nothing for a file that is no Windows program.
pub fn imports(path: &Path) -> Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    let (file, size) = (File::open(path).about(path)?, disk::size(path)?);
    let mut program = Program { file, sections: Vec::new(), headers: 0 };
    let head = program.read(0, 64);
    let start = number(&head, 60, 4);
    if !head.starts_with(b"MZ") || head.len() < 64 || start + 24 > size {
        return Ok(found);
    }
    let coff = program.read(start, 24);
    let (count, optional) = (number(&coff, 6, 2), number(&coff, 20, 2));
    if !coff.starts_with(b"PE\0\0") || !(1..=96).contains(&count) || start + 24 + optional > size {
        return Ok(found);
    }
    let about = program.read(start + 24, optional as usize);
    let (table, wide) = match number(&about, 0, 2) {
        0x10B => (96, 4),
        0x20B => (112, 8),
        _ => return Ok(found),
    };
    if about.len() < table + 16 {
        return Ok(found);
    }
    let (address, length) = (number(&about, table + 8, 4), number(&about, table + 12, 4));
    program.headers = start + 24 + optional;
    let rows = program.read(program.headers, 40 * count as usize);
    if address == 0 || length == 0 || rows.len() < 40 * count as usize {
        return Ok(found);
    }
    program.sections = rows.chunks(40).map(|row| [number(row, 12, 4), number(row, 8, 4).max(number(row, 16, 4)), number(row, 16, 4), number(row, 20, 4)]).collect();
    let Some(list) = program.place(address) else { return Ok(found) };
    for at in 0..(length / 20).min(4096) {
        let row = program.read(list + at * 20, 20);
        let (names, name, first) = (number(&row, 0, 4), number(&row, 12, 4), number(&row, 16, 4));
        if row.len() < 20 || names == 0 && name == 0 && first == 0 {
            break;
        }
        if let Some(place) = program.place(name) {
            found.insert(program.word(place));
        }
        let Some(place) = program.place(if names != 0 { names } else { first }) else { continue };
        let all = program.read(place, 16384 * wide);
        for one in all.chunks_exact(wide).map(|one| number(one, 0, wide)).take_while(|&one| one != 0).filter(|one| one >> (wide * 8 - 1) == 0) {
            if let Some(place) = program.place(one) {
                found.insert(program.word(place + 2));
            }
        }
    }
    found.remove("");
    Ok(found)
}

/// The DLLs that a program cannot start without.
pub fn needed_dlls(path: &Path) -> Result<Vec<String>> {
    Ok(imports(path)?.into_iter().filter(|name| name.ends_with(".dll")).collect())
}

fn flags_in(path: &Path) -> Result<BTreeSet<&'static str>> {
    let (mut flags, mut file, mut data) = (BTreeSet::new(), File::open(path).about(path)?, Vec::new());
    loop {
        let kept = data.len().min(32);
        data.drain(..data.len() - kept);
        if (&mut file).take(1 << 20).read_to_end(&mut data).about(path)? == 0 {
            return Ok(flags);
        }
        data.make_ascii_lowercase();
        for (flag, words) in [("Network Access", &NETWORK_WORDS[..]), ("Credential Access", &SECRET_WORDS), ("Packed/Obfuscated", &PACKER_WORDS)] {
            if !flags.contains(flag) && words.iter().any(|word| contains(&data, word)) {
                flags.insert(flag);
            }
        }
        if flags.len() == 3 {
            return Ok(flags);
        }
    }
}

pub fn assess_file(path: &Path, digest: Option<&str>, registry: &HashRegistry) -> Result<Verdict> {
    let digest = digest.map_or_else(|| sha256_file(path), |digest| Ok(digest.to_string()))?;
    if let Some(note) = registry.blocked.get(&digest) {
        return Ok(Verdict::new("Blocked", note));
    }
    let (ending, note) = (disk::ending(path), registry.trusted.get(&digest));
    let trusted = note.map_or("", String::as_str);
    if !runs(&ending) {
        return Ok(Verdict::new(if note.is_some() { "Verified" } else { "Data" }, trusted));
    }
    let (mut flags, binary) = (flags_in(path)?, BINARIES.contains(&ending.as_str()));
    if binary {
        let asked = imports(path)?;
        if NETWORK_IMPORTS.iter().any(|name| asked.contains(*name)) {
            flags.insert("Network Access");
        }
        if asked.is_empty() && disk::head(path, 2)? == b"MZ" {
            flags.insert("Invalid or unreadable PE");
        }
    }
    let badge = ["Credential Access", "Network Access", "Packed/Obfuscated"].into_iter().find(|flag| flags.contains(flag))
        .unwrap_or(if note.is_some() { "Verified" } else if binary { "Unverified Binary" } else { "Unverified Script" });
    let details = flags.into_iter().collect::<Vec<_>>().join(", ");
    Ok(Verdict::new(badge, if details.is_empty() { trusted } else { &details }))
}
