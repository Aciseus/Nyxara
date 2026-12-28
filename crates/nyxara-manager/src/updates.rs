//! New versions of Nyxara itself, from its own page on GitHub. A new Nyxara.exe is only used when it has the checksum that the release
//! names.

use crate::disk::{self, About};
use crate::net::{self, Ask, Reply};
use crate::util::{self, hex, token};
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

pub const PAGE: &str = "https://github.com/Aciseus/Nyxara/releases";
const API: &str = "https://api.github.com/repos/Aciseus/Nyxara/releases";
const PROGRAM: &str = "Nyxara.exe";
const SUMS: &str = "SHA256SUMS.txt";
const MOST: u64 = 512 << 20;
/// The version before, renamed while the new one takes its place. It goes at the next start.
const BEFORE: &str = ".before";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// Name and address of each file.
    pub files: Vec<(String, String)>,
}

fn open(address: &str, seconds: u64) -> Result<Reply> {
    let ours = |url: &Url| url.host_str().is_some_and(|host| matches!(host, "github.com" | "api.github.com") || host.ends_with(".githubusercontent.com"));
    net::open(address, Ask { agent: "Nyxara", accept: "application/vnd.github+json, */*", patience: Duration::from_secs(seconds), allowed: &ours })
}

fn release(said: &Value) -> Result<Release> {
    let version = util::text(said, "tag_name");
    if version.is_empty() {
        bail!("GitHub returned a release without a version.");
    }
    let files = said["assets"].as_array().into_iter().flatten().map(|file| (util::text(file, "name").to_string(), util::text(file, "browser_download_url").to_string()));
    Ok(Release { version: version.into(), notes: util::text(said, "body").into(), files: files.filter(|(name, address)| !name.is_empty() && !address.is_empty()).collect() })
}

/// The published versions that can be installed, the newest first.
pub fn all() -> Result<Vec<Release>> {
    let data = match open(&format!("{API}?per_page=50"), 10) {
        Err(error) if net::refused(&error) == Some(404) => return Ok(Vec::new()),
        reply => reply?.all(8_000_000)?,
    };
    let said: Vec<Value> = serde_json::from_slice(&data).map_err(|_| anyhow!("GitHub returned an invalid release list."))?;
    let found = said.iter().filter(|one| one["draft"] != true).map(release).collect::<Result<Vec<_>>>()?;
    Ok(found.into_iter().filter(|one| [PROGRAM, SUMS].iter().all(|wanted| one.files.iter().any(|(name, _)| name == wanted))).collect())
}

/// The newest finished version, or nothing while there is none.
pub fn latest() -> Result<Option<Release>> {
    match open(&format!("{API}/latest"), 10) {
        Err(error) if net::refused(&error) == Some(404) => Ok(None),
        reply => release(&serde_json::from_slice(&reply?.all(4_000_000)?)?).map(Some),
    }
}

/// The checksum of a file, from a list in the form that sha256sum writes.
pub fn checksum(list: &str, name: &str) -> Result<String> {
    let found: Vec<&str> = list.lines().filter_map(|line| line.trim().split_once(char::is_whitespace)).filter(|(_, file)| file.trim().trim_start_matches('*') == name).map(|(sum, _)| sum).collect();
    match found[..] {
        [sum] if sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit()) => Ok(sum.to_lowercase()),
        _ => bail!("The list of checksums of this version has no proper entry for {name}."),
    }
}

/// Get the program of a version into `folder`, and compare it with its checksum.
pub fn download(release: &Release, folder: &Path) -> Result<PathBuf> {
    let address = |wanted: &str| match release.files.iter().filter(|(name, _)| name == wanted).collect::<Vec<_>>()[..] {
        [(_, address)] => Ok(address),
        _ => Err(anyhow!("This version is missing {PROGRAM} or its {SUMS}.")),
    };
    let sums = open(address(SUMS)?, 60)?.all(1_000_000)?;
    let expected = checksum(&String::from_utf8_lossy(&sums), PROGRAM)?;
    let staged = folder.join(format!(".NyxaraUpdate-{}.exe", token(8)));
    let taken = (|| {
        let (mut reply, mut out) = (open(address(PROGRAM)?, 60)?, std::fs::File::create(&staged).about(&staged)?);
        let (mut hasher, mut block, mut size) = (Sha256::new(), vec![0; 1 << 17], 0);
        loop {
            let read = reply.read(&mut block)?;
            if read == 0 { break; }
            size += read as u64;
            if size > MOST {
                bail!("The new version is unexpectedly large.");
            }
            hasher.update(&block[..read]);
            out.write_all(&block[..read]).about(&staged)?;
        }
        out.sync_all().about(&staged)?;
        if hex(hasher.finalize()) != expected {
            bail!("The new {PROGRAM} does not match its checksum, so it was deleted.");
        }
        Ok(())
    })();
    if let Err(error) = taken {
        let _ = disk::remove(&staged);
        return Err(error);
    }
    Ok(staged)
}

/// Put the new program where the old one is. Windows lets a program that runs be renamed, but not replaced.
pub fn swap(staged: &Path, program: &Path) -> Result<()> {
    let before = disk::with_name(program, format!("{}{BEFORE}", disk::name(program)));
    disk::remove(&before)?;
    disk::rename(program, &before)?;
    if let Err(error) = disk::rename(staged, program) {
        disk::rename(&before, program)?;
        return Err(error);
    }
    Ok(())
}

/// Take the version before away, once it has ended.
pub fn tidy(program: &Path) {
    let before = disk::with_name(program, format!("{}{BEFORE}", disk::name(program)));
    for _ in 0..20 {
        if !before.exists() || disk::remove(&before).is_ok() { return; }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_proper_checksum_counts() {
        let sum = "AB".repeat(32);
        assert_eq!(checksum(&format!("{sum} *Nyxara.exe\n{} other.zip", "0".repeat(64)), PROGRAM).unwrap(), sum.to_lowercase());
        for wrong in [String::new(), "12 Nyxara.exe".into(), format!("{sum} Nyxara.exe\n{sum} Nyxara.exe"), format!("{sum} Other.exe")] {
            assert!(checksum(&wrong, PROGRAM).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_new_program_takes_the_place_of_the_old_one() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-swap").unwrap();
        let (program, staged) = (holder.join("Nyxara.exe"), holder.join("new.exe"));
        disk::write(&program, b"old").unwrap();
        assert!(swap(&staged, &program).is_err() && disk::read(&program).unwrap() == b"old");
        disk::write(&staged, b"new").unwrap();
        swap(&staged, &program).unwrap();
        assert_eq!(disk::read(&program).unwrap(), b"new");
        tidy(&program);
        assert_eq!(disk::list(&*holder).unwrap().len(), 1);
    }
}
