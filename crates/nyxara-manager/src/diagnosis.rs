//! What went wrong, in words: logs of the game, error reports of Windows, and the mod that was mentioned last.

use indexmap::IndexMap;
use nyxara_core::error::{bail, Result};
use nyxara_manager::disk;
use nyxara_manager::records::Mod;
use nyxara_manager::windows;
use regex::Regex;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The end of a file.
pub fn tail(path: &Path, most: u64) -> Result<Vec<u8>> {
    use disk::About;
    let (mut data, size) = (Vec::new(), disk::size(path)?);
    let mut file = std::fs::File::open(path).about(path)?;
    file.seek(SeekFrom::Start(size.saturating_sub(most))).and_then(|_| file.read_to_end(&mut data)).about(path)?;
    Ok(data)
}

/// Whether a name fits a pattern such as `*.log`.
fn fits(name: &str, pattern: &str) -> bool {
    match pattern.split_once('*') {
        None => name.eq_ignore_ascii_case(pattern),
        Some((start, rest)) => name.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start)) && (start.len()..=name.len()).filter(|&at| name.is_char_boundary(at)).any(|at| fits(&name[at..], rest)),
    }
}

/// Files in a folder that fit patterns such as `logs/*.log`.
pub fn glob(folder: &Path, patterns: &[String]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for pattern in patterns {
        let mut places = vec![folder.to_path_buf()];
        for part in pattern.split(['/', '\\']).filter(|part| !part.is_empty() && *part != "..") {
            places = places.iter().flat_map(|place| disk::list(place).unwrap_or_default()).filter(|path| fits(&disk::name(path), part)).collect();
        }
        for path in places {
            if path.is_file() && !found.contains(&path) { found.push(path); }
        }
    }
    found
}

pub fn read_logs(folder: Option<&Path>, patterns: &[String]) -> IndexMap<String, Vec<String>> {
    let Some(folder) = folder.filter(|folder| folder.is_dir()) else { return IndexMap::new() };
    glob(folder, patterns).iter().filter_map(|path| {
        let data = tail(path, 200_000).ok()?;
        Some((disk::below(path, folder), String::from_utf8_lossy(&data).lines().map(String::from).collect()))
    }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    pub id: String,
    pub file: String,
    pub line: String,
    pub error: bool,
}

/// The mod whose file comes last in the log. A lead, not proof.
pub fn last_mentioned_mod<'a>(lines: impl DoubleEndedIterator<Item = &'a str>, mods: &IndexMap<String, Mod>, order: &[String]) -> Option<Lead> {
    let mut owners: HashMap<String, Vec<&String>> = HashMap::new();
    for id in order {
        for name in mods.get(id)?.files.keys().map(|rel| disk::name(rel).to_lowercase()).filter(|name| name.len() > 4) {
            let known = owners.entry(name).or_default();
            if !known.contains(&id) { known.push(id); }
        }
    }
    if owners.is_empty() {
        return None;
    }
    let mut names: Vec<&String> = owners.keys().collect();
    names.sort_by_key(|name| (std::cmp::Reverse(name.len()), *name));
    let any = Regex::new(&format!("(?i){}", names.iter().map(|name| regex::escape(name)).collect::<Vec<_>>().join("|"))).ok()?;
    let part = |letter: char, dot: bool| letter.is_alphanumeric() || letter == '_' || letter == '-' || dot && letter == '.';
    for line in lines.rev() {
        for found in any.find_iter(line).collect::<Vec<_>>().into_iter().rev() {
            if line[..found.start()].chars().next_back().is_some_and(|letter| part(letter, true)) || line[found.end()..].chars().next().is_some_and(|letter| part(letter, false)) {
                continue;                                // only a piece of another name
            }
            if let [one] = owners[&found.as_str().to_lowercase()][..] {
                let error = pattern!(r"(?i)\b(error|fatal|exception|crash(?:ed)?|access violation|failed)\b").is_match(line);
                return Some(Lead { id: one.clone(), file: found.as_str().into(), line: line.trim().into(), error });
            }
        }
    }
    None
}

/// What Windows noted about crashes of the game, the newest first.
pub fn windows_crash_events(exe: &str) -> Result<Vec<String>> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let asked = windows::quietly(Command::new(windows::system_dir().join("wevtutil.exe")).args(["qe", "Application", "/q:*[System[Provider[@Name='Application Error']]]", "/c:40", "/rd:true", "/f:text"])).output()?;
    if !asked.status.success() {
        bail!("{}", String::from_utf8_lossy(&asked.stderr).trim());
    }
    Ok(events_for(&String::from_utf8_lossy(&asked.stdout), exe))
}

pub fn events_for(text: &str, exe: &str) -> Vec<String> {
    let exe = exe.to_lowercase();
    pattern!(r"(?m)^Event\[\d+\]:?").split(text).map(str::trim).filter(|one| !one.is_empty() && one.to_lowercase().contains(&exe)).take(5).map(String::from).collect()
}
