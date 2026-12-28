//! Small shared helpers: fingerprints, safe paths, names, JSON files.

use nyxara_core::error::{bail, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::state::State;
use parking_lot::Mutex;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A pattern that is made once.
#[macro_export]
macro_rules! pattern {
    ($text:expr) => {{
        static MADE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($text).expect("a pattern of Nyxara"));
        &*MADE
    }};
}

pub fn hex(data: impl AsRef<[u8]>) -> String {
    data.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(data: impl AsRef<[u8]>) -> String {
    hex(Sha256::digest(data))
}

pub fn sha256_file(path: impl AsRef<Path>) -> Result<String> {
    hash_file(path.as_ref(), "sha256")
}

/// Hands all of a file to `take`, piece by piece.
fn pieces(path: &Path, mut take: impl FnMut(&[u8])) -> Result<()> {
    let (mut file, mut block) = (File::open(path).about(path)?, vec![0; 1 << 20]);
    loop {
        match file.read(&mut block).about(path)? {
            0 => return Ok(()),
            read => take(&block[..read]),
        }
    }
}

pub fn hash_file(path: &Path, algorithm: &str) -> Result<String> {
    match algorithm {
        "sha256" => {
            let mut hasher = Sha256::new();
            pieces(path, |block| hasher.update(block))?;
            Ok(hex(hasher.finalize()))
        }
        "blake3" => {
            let mut hasher = blake3::Hasher::new();
            pieces(path, |block| {
                hasher.update(block);
            })?;
            Ok(hasher.finalize().to_hex().to_string())
        }
        _ => bail!("Unsupported file hash algorithm: {algorithm}"),
    }
}

/// Copy a file with its date, and return the fingerprint of what was written.
pub fn copy_hashed(from: &Path, to: &Path, algorithm: &str) -> Result<String> {
    disk::copy(from, to)?;
    hash_file(to, algorithm)
}

/// The fingerprint of a file. Those of large files are remembered for as long as the file has the same size and date.
pub fn file_hash(path: &Path, algorithm: &str, state: &State) -> Result<String> {
    if algorithm != "blake3" {
        return hash_file(path, algorithm);
    }
    let before = disk::about(path)?;
    if let Some(known) = state.fingerprint(path, before.len(), disk::changed(&before), algorithm)? {
        return Ok(known);
    }
    let digest = hash_file(path, algorithm)?;
    let after = disk::about(path)?;
    if after.len() != before.len() || disk::changed(&after) != disk::changed(&before) {
        bail!("{} changed while computing its BLAKE3 fingerprint.", path.display());
    }
    state.set_fingerprint(path, after.len(), disk::changed(&after), algorithm, &digest)?;
    Ok(digest)
}

/// Letters and digits that no one else has: for names of folders and runs.
pub fn token(length: usize) -> String {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seed = format!("{now} {} {} {:p}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed), &now);
    sha256(seed)[..length.min(64)].to_string()
}

/// A program that is safe to start without a shell. Windows runs .bat and .cmd files through cmd.exe, which would let arguments
/// be taken for commands, so those are refused.
pub fn check_command<'a>(program: &Path, arguments: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let name = program.to_string_lossy();
    if matches!(disk::ending(name.trim_end_matches([' ', '.'])).as_str(), ".bat" | ".cmd") {
        bail!("Refusing to start a batch file: {name}");
    }
    let broken = |part: &str| part.contains(['\0', '\r', '\n']);
    if broken(&name) {
        bail!("Invalid command argument: {name:?}");
    }
    match arguments.into_iter().find(|part| broken(part)) {
        Some(part) => bail!("Invalid command argument: {part:?}"),
        None => Ok(()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    Number(u128),
    Word(String),
}

/// A sort key for names, alphabetical the way people read them: case does not count, and numbers go by their value (aim_2 before
/// aim_10).
pub fn natural(name: &str) -> Vec<Piece> {
    let (name, mut pieces) = (name.to_lowercase(), Vec::new());
    let mut rest = name.as_str();
    while !rest.is_empty() {
        let digits = rest.starts_with(|letter: char| letter.is_ascii_digit());
        let end = rest.find(|letter: char| letter.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (piece, left) = rest.split_at(end);
        pieces.push(if digits { piece.parse().map_or_else(|_| Piece::Word(piece.into()), Piece::Number) } else { Piece::Word(piece.into()) });
        rest = left;
    }
    pieces
}

pub fn slug(text: &str) -> String {
    let made: String = pattern!("[^a-z0-9]+").replace_all(&text.to_lowercase(), "-").trim_matches('-').chars().take(64).collect();
    if made.is_empty() { "mod".into() } else { made }
}

fn is_reserved(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or("").to_lowercase();
    matches!(name.as_str(), "con" | "prn" | "aux" | "nul")
        || (name.len() == 4 && (name.starts_with("com") || name.starts_with("lpt")) && matches!(name.as_bytes()[3], b'1'..=b'9'))
}

/// A path from an archive or a manifest as a safe relative one with `/` between its parts. Refused are absolute paths, drives, `..`,
/// alternate data streams, names that Windows keeps for devices, and dots or spaces at the end of a name.
pub fn safe_rel(path: &str) -> Result<String> {
    let path = path.replace('\\', "/");
    if path.starts_with('/') || pattern!("^[A-Za-z]:").is_match(&path) {
        bail!("absolute path not allowed: '{path}'");
    }
    let parts: Vec<&str> = path.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    if parts.is_empty() {
        bail!("empty path");
    }
    for part in &parts {
        if *part == ".." || part.contains(|letter: char| "<>:\"|?*".contains(letter) || letter < ' ') || part.ends_with([' ', '.']) {
            bail!("unsafe path component '{part}' in '{path}'");
        }
        if is_reserved(part) {
            bail!("reserved name '{part}' in '{path}'");
        }
    }
    Ok(parts.join("/"))
}

/// A file name that every Windows folder takes.
pub fn safe_name(text: &str) -> String {
    let name: String = text.chars().map(|letter| if "<>:\"/\\|?*".contains(letter) || letter < ' ' { '_' } else { letter }).collect();
    let name: String = name.trim_matches([' ', '.']).chars().take(120).collect();
    if is_reserved(&name) { format!("_{name}") } else if name.is_empty() { "file".into() } else { name }
}

/// The whole path of something, without links in it. What does not exist yet is taken as it is written.
pub fn resolve(path: impl AsRef<Path>) -> PathBuf {
    let whole = std::path::absolute(&path).unwrap_or_else(|_| path.as_ref().to_path_buf());
    let mut plain = PathBuf::new();
    for part in whole.components() {
        if part == Component::ParentDir { plain.pop(); } else { plain.push(part); }
    }
    let (mut there, mut rest) = (plain.as_path(), Vec::new());
    loop {
        if let Ok(found) = there.canonicalize() {
            let text = found.to_string_lossy();
            let mut found = match text.strip_prefix(r"\\?\UNC\") {
                Some(share) => PathBuf::from(format!(r"\\{share}")),
                None => PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text)),
            };
            found.extend(rest.iter().rev());
            return found;
        }
        match (there.parent(), there.file_name()) {
            (Some(up), Some(name)) => { rest.push(name.to_os_string()); there = up; }
            _ => return plain,
        }
    }
}

/// A path as Windows compares it: capitals do not count.
pub fn norm(path: impl AsRef<Path>) -> String {
    let text = path.as_ref().to_string_lossy().into_owned();
    if cfg!(windows) { text.replace('/', "\\").trim_end_matches('\\').to_lowercase() } else { text }
}

pub fn same_path(one: impl AsRef<Path>, two: impl AsRef<Path>) -> bool {
    norm(resolve(one)) == norm(resolve(two))
}

pub fn is_within(child: impl AsRef<Path>, parent: impl AsRef<Path>) -> bool {
    PathBuf::from(norm(resolve(child))).starts_with(norm(resolve(parent)))
}

pub fn env_path(name: &str) -> Option<PathBuf> {
    #[cfg(test)]
    return nyxara_manager::tests::env(name);
    #[cfg(not(test))]
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

pub fn home() -> PathBuf {
    env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// Take the user's home folder, and with it their name, out of a report that may be posted in public.
pub fn hide_user(text: &str) -> String {
    let home = home().to_string_lossy().into_owned();
    if home.len() < 4 {
        return text.to_string();
    }
    [home.replace('\\', r"\\"), home.clone(), home.replace('\\', "/")].iter().fold(text.to_string(), |text, shape| {
        Regex::new(&format!("(?i){}", regex::escape(shape))).map_or(text.clone(), |found| found.replace_all(&text, "<home>").into_owned())
    })
}

/// Windows cannot replace a file while it is being read, and two threads may save the same one.
static WRITING: Mutex<()> = Mutex::new(());

/// What a JSON file says, or nothing when it is missing or damaged.
pub fn read_json<T: DeserializeOwned>(path: impl AsRef<Path>) -> Option<T> {
    let data = { let _one = WRITING.lock(); std::fs::read(path).ok()? };
    serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data)).ok()
}

/// Write a JSON file in one step, so that a crash leaves the old one or the new one.
pub fn write_json(path: impl AsRef<Path>, data: &impl Serialize) -> Result<()> {
    let (path, text) = (path.as_ref(), serde_json::to_vec_pretty(data)?);
    disk::make_parent(path)?;
    let fresh = path.with_file_name(format!("{}.tmp", disk::name(path)));
    let _one = WRITING.lock();
    File::create(&fresh).and_then(|mut file| file.write_all(&text)).about(&fresh)?;
    replace_with(&fresh, path)
}

/// Put a new file in the place of an old one. A virus scanner can hold a new file for a moment.
pub fn replace_with(fresh: &Path, path: &Path) -> Result<()> {
    for _ in 0..19 {
        match std::fs::rename(fresh, path) {
            Err(error) if disk::refused(&error) => std::thread::sleep(Duration::from_millis(50)),
            result => return result.about(path),
        }
    }
    std::fs::rename(fresh, path).about(path)
}

pub fn human_size(bytes: f64) -> String {
    let (mut left, units) = (bytes, ["B", "KB", "MB", "GB"]);
    for unit in units {
        if left < 1024.0 || unit == "GB" {
            return if unit == "B" { format!("{left:.0} B") } else { format!("{left:.1} {unit}") };
        }
        left /= 1024.0;
    }
    unreachable!()
}

/// 1,234,567
pub fn thousands(number: impl Into<i128>) -> String {
    let number = number.into();
    let (digits, mut out) = (number.unsigned_abs().to_string(), String::new());
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 { out.push(','); }
        out.push(digit);
    }
    if number < 0 { format!("-{out}") } else { out }
}

/// Now, as `format` says it, in the time of this place.
pub fn now(format: &str) -> String {
    chrono::Local::now().format(format).to_string()
}

pub fn seconds_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// The words of a JSON value, or nothing.
pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The first `most` letters.
pub fn cut(text: &str, most: usize) -> &str {
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at])
}
