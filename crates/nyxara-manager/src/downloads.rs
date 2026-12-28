//! Mod files from GitHub releases: lists of versions with their notes, and downloads that are checked.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::manifest::cmp_version;
use nyxara_manager::net::{self, Ask, Reply, Url};
use nyxara_manager::util::hex;
use nyxara_manager::util;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ARCHIVES: [&str; 3] = [".zip", ".7z", ".rar"];
const LOOSE: [&str; 2] = [".asi", ".dll"];
/// Nothing larger is downloaded.
pub const MOST: u64 = 8 << 30;

/// The user stopped it.
#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "Stopped.")
    }
}

impl std::error::Error for Cancelled {}

/// The site did not hand the file over here, so the user's own browser has to get it.
#[derive(Debug)]
pub struct NeedsBrowser(pub String);

impl fmt::Display for NeedsBrowser {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{}", self.0)
    }
}

impl std::error::Error for NeedsBrowser {}

pub fn is_repo(name: &str) -> bool {
    pattern!(r"^[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}$").is_match(name)
}

fn on_github(url: &Url) -> bool {
    url.host_str().is_some_and(|host| matches!(host, "github.com" | "api.github.com") || host.ends_with(".githubusercontent.com"))
}

/// Open an address on GitHub, and only there, also after redirects.
pub fn open(address: &str, seconds: u64) -> Result<Reply> {
    if !Url::parse(address).is_ok_and(|url| on_github(&url)) {
        bail!("This file is not on GitHub.");
    }
    net::open(address, Ask { agent: "Nyxara", accept: "*/*", patience: Duration::from_secs(seconds), allowed: &on_github })
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub digest: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub notes: String,
    pub url: String,
    pub test: bool,
    pub files: Vec<Asset>,
}

/// Published versions, the newest first.
pub fn releases(repo: &str) -> Result<Vec<Release>> {
    if !is_repo(repo) {
        bail!("Not a GitHub project: '{repo}'");
    }
    let data = open(&format!("https://api.github.com/repos/{repo}/releases?per_page=20"), 20)?.all(8_000_000)?;
    let all: Vec<Value> = serde_json::from_slice(&data).map_err(|_| anyhow!("GitHub sent an unexpected reply."))?;
    let ends = |file: &Asset, endings: &[&str]| endings.contains(&disk::ending(&file.name).as_str());
    let truth = |one: &Value, key: &str| one.get(key).and_then(Value::as_bool).unwrap_or(false);
    Ok(all.iter().filter(|one| !truth(one, "draft") && !util::text(one, "tag_name").is_empty()).map(|one| {
        let mut files: Vec<Asset> = one.get("assets").and_then(Value::as_array).into_iter().flatten().map(|file| Asset {
            name: util::text(file, "name").into(), url: util::text(file, "browser_download_url").into(),
            size: file.get("size").and_then(Value::as_u64).unwrap_or(0), digest: util::text(file, "digest").into(),
        }).filter(|file| !file.url.is_empty() && (ends(file, &ARCHIVES) || ends(file, &LOOSE))).collect();
        if files.iter().any(|file| ends(file, &ARCHIVES)) {
            files.retain(|file| ends(file, &ARCHIVES));
        }
        Release {
            version: util::text(one, "tag_name").into(), date: util::cut(util::text(one, "published_at"), 10).into(), notes: util::text(one, "body").into(),
            url: format!("https://github.com/{repo}/releases"), test: truth(one, "prerelease"), files,
        }
    }).collect())
}

/// Latest finished version, or the latest test version of a project that has no finished one.
pub fn newest(found: &[Release]) -> Option<&Release> {
    found.iter().find(|one| !one.test).or(found.first())
}

/// The notes of every version after the installed one, the newest first.
pub fn notes_since(found: &[Release], latest: &Release, installed: &str) -> String {
    let mut newer: Vec<&Release> = found.iter().filter(|one| cmp_version(&one.version, installed).is_gt() && (latest.test || !one.test)).collect();
    if newer.is_empty() { newer.push(latest); }
    newer.iter().map(|one| {
        let (date, notes) = (if one.date.is_empty() { String::new() } else { format!(" ({})", one.date) }, one.notes.trim());
        format!("## {}{date}\n\n{}", one.version, if notes.is_empty() { "No release notes." } else { notes })
    }).collect::<Vec<_>>().join("\n\n")
}

/// Words in file names that tell whom a file is for. A release often has one archive per runner.
const FOR_RUNNER: [(&str, &[&str]); 4] = [("VIctory", &["victory", "foxhound"]), ("darner", &["darner"]), ("larp", &["larp"]), ("VODKA", &["vodka", "larp"])];

fn key(text: &str) -> String {
    text.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Whether one of these words stands in the text on its own.
fn has_word(text: &str, words: &[&str]) -> bool {
    let text = text.to_lowercase();
    words.iter().any(|word| text.match_indices(word).any(|(at, _)| {
        !text[..at].ends_with(|letter: char| letter.is_ascii_lowercase()) && !text[at + word.len()..].starts_with(|letter: char| letter.is_ascii_lowercase())
    }))
}

/// The files of a release that can be the mod itself, for the runner in use. One is left in most cases, the likely one first.
pub fn fitting(files: &[Asset], repo: &str, runner: &str) -> Vec<Asset> {
    let mut files = files.to_vec();
    let mut keep = |test: &dyn Fn(&str) -> bool| {
        let left: Vec<Asset> = files.iter().filter(|file| test(&file.name.to_lowercase())).cloned().collect();
        if !left.is_empty() { files = left; }
        files.clone()
    };
    let name = key(repo.rsplit('/').next().unwrap_or(""));
    keep(&|file| key(file).contains(&name));
    let left = keep(&|file| !has_word(file, &["loader", "sdk", "src", "source", "symbols", "pdb", "debug", "linux", "macos", "android", "docs", "doc"]));
    let words = || FOR_RUNNER.iter().flat_map(|(_, words)| *words);
    if let Some((_, mine)) = FOR_RUNNER.iter().find(|(name, _)| *name == runner).filter(|_| left.iter().any(|file| words().any(|word| file.name.to_lowercase().contains(word)))) {
        keep(&|file| mine.iter().any(|word| file.contains(word)) || !words().any(|word| file.contains(word)));
    }
    keep(&|file| !["linux", "macos", "darwin", "arm64", "aarch64"].iter().any(|word| file.contains(word)));
    files.sort_by_key(|file| {
        let low = file.name.to_lowercase();
        (!ARCHIVES.contains(&disk::ending(&low).as_str()), !(low.contains("win") || low.contains("x64")), file.name.chars().count())
    });
    files
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Project {
    pub repo: String,
    pub about: String,
    pub stars: u64,
}

fn search(words: &str) -> Result<Vec<Project>> {
    let address = Url::parse_with_params("https://api.github.com/search/repositories?per_page=10", [("q", words)])?;
    let data = match open(address.as_str(), 20) {
        Ok(reply) => reply.all(4_000_000)?,
        Err(error) => return match net::refused(&error) {
            Some(422) => Ok(Vec::new()),                 // GitHub knows no such user
            Some(403 | 429) => Err(anyhow!("GitHub is busy. Try again in a minute.")),
            Some(code) => Err(anyhow!("GitHub answered {code}.")),
            None => Err(error),
        },
    };
    let found: Value = serde_json::from_slice(&data)?;
    Ok(found.get("items").and_then(Value::as_array).into_iter().flatten().map(|one| Project {
        repo: util::text(one, "full_name").into(), about: util::text(one, "description").into(), stars: one.get("stargazers_count").and_then(Value::as_u64).unwrap_or(0),
    }).filter(|one| is_repo(&one.repo)).collect())
}

/// GitHub project of a mod whose page says "hosted on GitHub" without the address: (certain, possible).
///
/// Certain means that the project belongs to the author named on the page and has the mod's name. Anything else could be somebody's
/// copy with something added, so the user is asked.
pub fn projects(title: &str, author: &str) -> Result<(String, Vec<Project>)> {
    let name = pattern!(r"[:|(\u{2013}\u{2014}]| - ").split(title).next().unwrap_or("").trim();
    let wanted = key(name);
    if wanted.len() < 3 {
        return Ok(Default::default());
    }
    let words = pattern!("[A-Za-z0-9]+").find_iter(name).map(|word| word.as_str()).collect::<Vec<_>>().join(" ");
    let last = |one: &Project| key(one.repo.split_once('/').map_or("", |(_, name)| name));
    if pattern!(r"^[A-Za-z0-9][A-Za-z0-9-]{0,38}$").is_match(author) {
        let mut mine = search(&format!("{words} user:{author}"))?;
        mine.retain(|one| one.repo.split('/').next().is_some_and(|owner| owner.eq_ignore_ascii_case(author)));
        let mut same: Vec<Project> = mine.iter().filter(|one| last(one) == wanted).cloned().collect();
        if same.is_empty() {
            same = mine.into_iter().filter(|one| last(one).contains(&wanted)).collect();
        }
        match same.len() {
            0 => {}
            1 => return Ok((same.remove(0).repo, Vec::new())),
            _ => return Ok((String::new(), same)),
        }
    }
    Ok((String::new(), search(&format!("{words} in:name"))?.into_iter().filter(|one| last(one) == wanted).take(6).collect()))
}

pub fn file_name(name: &str) -> String {
    let name = pattern!(r#"[<>:"/\\|?*\x00-\x1f]+"#).replace_all(name, "-");
    let name = name.trim_matches([' ', '.', '-']);
    let short: String = name.chars().skip(name.chars().count().saturating_sub(120)).collect();
    if short.is_empty() { "mod.zip".into() } else { short }
}

/// How a download is told about, and how it is held back.
pub struct Watch<'a> {
    /// Hears how much has arrived, of how much, and how fast: bytes, and bytes a second.
    pub progress: &'a dyn Fn(u64, u64, f64),
    pub stopped: &'a dyn Fn() -> bool,
    /// The highest speed in bytes a second, or 0.
    pub limit: &'a dyn Fn() -> f64,
}

/// Take a reply into a file. Nothing is left behind unless it arrived whole and unchanged.
pub fn save(mut reply: impl Read, file: &Asset, size: u64, folder: &Path, watch: &Watch) -> Result<PathBuf> {
    disk::make_dir(folder)?;
    let target = folder.join(file_name(&file.name));
    let part = folder.join(format!("{}.part", disk::name(&target)));
    let taken = (|| {
        let (mut out, mut block, mut hasher) = (std::fs::File::create(&part).about(&part)?, vec![0; 1 << 17], Sha256::new());
        let (started, mut last, mut shown, mut done) = (Instant::now(), Instant::now(), None::<Instant>, 0u64);
        loop {
            let read = reply.read(&mut block).map_err(|_| anyhow!("The download stopped early. Try again."))?;
            if read == 0 { break; }
            if (watch.stopped)() {
                return Err(Cancelled.into());
            }
            done += read as u64;
            if done > MOST {
                bail!("This file is larger than 8 GB.");
            }
            hasher.update(&block[..read]);
            out.write_all(&block[..read]).about(&part)?;
            let (now, most) = (Instant::now(), (watch.limit)());
            if most > 0.0 {
                let wait = read as f64 / most - (now - last).as_secs_f64();
                if wait > 0.0 { std::thread::sleep(Duration::from_secs_f64(wait.min(2.0))); }
            }
            last = Instant::now();
            if shown.is_none_or(|shown| now - shown > Duration::from_millis(80)) {
                shown = Some(now);
                (watch.progress)(done, size, done as f64 / (now - started).as_secs_f64().max(0.001));
            }
        }
        if file.size > 0 && done != file.size {
            bail!("The download stopped early. Try again.");
        }
        if file.digest.strip_prefix("sha256:").is_some_and(|expected| !expected.eq_ignore_ascii_case(&hex(hasher.finalize()))) {
            bail!("The downloaded file does not match the one on GitHub, so it was deleted.");
        }
        drop(out);
        util::replace_with(&part, &target)?;
        (watch.progress)(done, done, 0.0);
        Ok(target.clone())
    })();
    let _ = disk::remove(&part);
    taken
}

/// Download one file of a release.
pub fn fetch(file: &Asset, folder: &Path, watch: &Watch) -> Result<PathBuf> {
    let reply = open(&file.url, 60)?;
    let size = if file.size > 0 { file.size } else { reply.size };
    save(reply, file, size, folder, watch)
}
