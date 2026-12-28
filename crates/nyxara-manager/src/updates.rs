//! New versions of Nyxara itself, from its own page on GitHub. A release has `Nyxara.exe`, or `Nyxara.zip` with the program in it. A
//! new program is only used when what was downloaded has the checksum that GitHub or the release names.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::net::{self, Ask, Reply};
use nyxara_manager::util::{self, hex, token};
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
const NOTHING: &str = "This version has no program that Nyxara can install. Get it from the GitHub page.";
/// The version before, renamed while the new one takes its place. It goes at the next start.
const BEFORE: &str = ".before";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub files: Vec<Offered>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offered {
    pub name: String,
    pub address: String,
    /// The checksum that GitHub has made of it, or nothing.
    pub sum: String,
}

impl Release {
    fn file(&self, name: &str) -> Option<&Offered> {
        self.files.iter().find(|file| file.name == name)
    }

    /// What can be installed of it, if there is a checksum to compare it with: the program, or an archive that has it.
    pub fn program(&self) -> Option<&Offered> {
        let packed = |file: &&Offered| { let name = file.name.to_lowercase(); name.starts_with("nyxara") && name.ends_with(".zip") && !name.contains("source") };
        self.file(PROGRAM).or_else(|| self.files.iter().find(packed)).filter(|file| !file.sum.is_empty() || self.file(SUMS).is_some())
    }

    /// Its own page.
    pub fn page(&self) -> String {
        if self.version.is_empty() { PAGE.into() } else { format!("{PAGE}/tag/{}", self.version) }
    }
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
    let files = said["assets"].as_array().into_iter().flatten().map(|file| Offered {
        name: util::text(file, "name").into(), address: util::text(file, "browser_download_url").into(),
        sum: util::text(file, "digest").strip_prefix("sha256:").filter(|sum| is_sum(sum)).unwrap_or("").to_lowercase(),
    });
    Ok(Release { version: version.into(), notes: util::text(said, "body").into(), files: files.filter(|file| !file.name.is_empty() && !file.address.is_empty()).collect() })
}

/// The published versions that can be installed, the newest first.
pub fn all() -> Result<Vec<Release>> {
    let data = match open(&format!("{API}?per_page=50"), 10) {
        Err(error) if net::refused(&error) == Some(404) => return Ok(Vec::new()),
        reply => reply?.all(8_000_000)?,
    };
    installable(&data)
}

fn installable(data: &[u8]) -> Result<Vec<Release>> {
    let said: Vec<Value> = serde_json::from_slice(data).map_err(|_| anyhow!("GitHub returned an invalid release list."))?;
    let found = said.iter().filter(|one| one["draft"] != true).map(release).collect::<Result<Vec<_>>>()?;
    Ok(found.into_iter().filter(|one| one.program().is_some()).collect())
}

/// Whether GitHub has been asked too often from this connection. It answers programs only so many times an hour.
pub fn is_busy(error: &nyxara_core::error::Error) -> bool {
    matches!(net::refused(error), Some(403 | 429))
}

/// The newest finished version, or nothing while there is none.
pub fn latest() -> Result<Option<Release>> {
    match open(&format!("{API}/latest"), 10) {
        Err(error) if net::refused(&error) == Some(404) => Ok(None),
        // the page for people always answers, but only the version can be seen from it
        Err(error) if is_busy(&error) => Ok(named(&open(&format!("{PAGE}/latest"), 10)?.url)),
        reply => release(&serde_json::from_slice(&reply?.all(4_000_000)?)?).map(Some),
    }
}

/// The version whose page this is.
fn named(page: &Url) -> Option<Release> {
    let (_, version) = page.path().split_once("/releases/tag/")?;
    (!version.is_empty()).then(|| Release { version: version.into(), ..Release::default() })
}

fn is_sum(sum: &str) -> bool {
    sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The checksum of a file, from a list in the form that sha256sum writes.
pub fn checksum(list: &str, name: &str) -> Result<String> {
    let found: Vec<&str> = list.lines().filter_map(|line| line.trim().split_once(char::is_whitespace)).filter(|(_, file)| file.trim().trim_start_matches('*') == name).map(|(sum, _)| sum).collect();
    match found[..] {
        [sum] if is_sum(sum) => Ok(sum.to_lowercase()),
        _ => bail!("The list of checksums of this version has no proper entry for {name}."),
    }
}

/// The checksums that a file has to have: GitHub's, and that of the release's own list. There is at least one.
fn expected(file: &Offered, list: Option<&str>) -> Result<Vec<String>> {
    let mut sums: Vec<String> = Some(file.sum.clone()).filter(|sum| !sum.is_empty()).into_iter().collect();
    match list.map(|list| checksum(list, &file.name)) {
        Some(Ok(sum)) => sums.push(sum),
        // a list may leave out the archive, but not the program
        Some(Err(error)) if file.name == PROGRAM || sums.is_empty() => return Err(error),
        _ => {}
    }
    if sums.is_empty() { bail!("{NOTHING}"); }
    Ok(sums)
}

/// Download a file and compare it with its checksums.
fn fetch(file: &Offered, target: &Path, sums: &[String]) -> Result<()> {
    let (mut reply, mut out) = (open(&file.address, 60)?, std::fs::File::create(target).about(target)?);
    let (mut hasher, mut block, mut size) = (Sha256::new(), vec![0; 1 << 17], 0);
    loop {
        let read = reply.read(&mut block)?;
        if read == 0 { break; }
        size += read as u64;
        if size > MOST {
            bail!("The new version is unexpectedly large.");
        }
        hasher.update(&block[..read]);
        out.write_all(&block[..read]).about(target)?;
    }
    out.sync_all().about(target)?;
    let sum = hex(hasher.finalize());
    if sums.iter().any(|expected| *expected != sum) {
        bail!("The downloaded file does not match the one on GitHub, so it was deleted.");
    }
    Ok(())
}

/// Take the program out of an archive: the one that lies in the fewest folders.
fn unpack(archive: &Path, target: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(archive).about(archive)?)?;
    let depth = |name: &str| name.split(['/', '\\']).count();
    let own = |name: &&str| name.rsplit(['/', '\\']).next().is_some_and(|last| last.eq_ignore_ascii_case(PROGRAM));
    let name = archive.file_names().filter(own).min_by_key(|name| depth(name)).map(str::to_string).ok_or_else(|| anyhow!("{NOTHING}"))?;
    let program = archive.by_name(&name)?;
    if program.size() > MOST {
        bail!("The new version is unexpectedly large.");
    }
    let (size, mut out) = (program.size(), std::fs::File::create(target).about(target)?);
    if std::io::copy(&mut program.take(MOST), &mut out).about(target)? != size {
        bail!("{NOTHING}");
    }
    out.sync_all().about(target)
}

/// Get the program of a version into `folder`.
pub fn download(release: &Release, folder: &Path) -> Result<PathBuf> {
    let file = release.program().ok_or_else(|| anyhow!("{NOTHING}"))?;
    let list = release.file(SUMS).map(|sums| open(&sums.address, 60)?.all(1_000_000)).transpose()?;
    let sums = expected(file, list.as_deref().map(String::from_utf8_lossy).as_deref())?;
    let staged = folder.join(format!(".NyxaraUpdate-{}.exe", token(8)));
    let taken = if file.name == PROGRAM { fetch(file, &staged, &sums) } else {
        let packed = staged.with_extension("zip");
        let taken = fetch(file, &packed, &sums).and_then(|()| unpack(&packed, &staged));
        let _ = disk::remove(&packed);
        taken
    };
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
    use nyxara_manager::updates::*;
    use serde_json::json;

    #[test]
    fn only_a_proper_checksum_counts() {
        let sum = "AB".repeat(32);
        assert_eq!(checksum(&format!("{sum} *Nyxara.exe\n{} other.zip", "0".repeat(64)), PROGRAM).unwrap(), sum.to_lowercase());
        for wrong in [String::new(), "12 Nyxara.exe".into(), format!("{sum} Nyxara.exe\n{sum} Nyxara.exe"), format!("{sum} Other.exe")] {
            assert!(checksum(&wrong, PROGRAM).is_err(), "{wrong}");
        }
    }

    /// As GitHub says it. The first versions had nothing but an archive.
    fn said(version: &str, files: &[(&str, &str)]) -> Value {
        let files: Vec<Value> = files.iter().map(|(name, digest)| json!({"name": name, "browser_download_url": format!("https://github.com/x/{name}"), "digest": digest})).collect();
        json!({"tag_name": version, "body": "Notes", "draft": false, "assets": files})
    }

    #[test]
    fn releases_with_a_program_or_an_archive_can_be_installed() {
        let sum = format!("sha256:{}", "AB".repeat(32));
        let mut draft = said("v9", &[("Nyxara.zip", &sum)]);
        draft["draft"] = true.into();
        let list = [
            draft, said("v5", &[("Nyxara.zip", &sum), (PROGRAM, "")]), said("v4", &[("Nyxara.zip", &sum), (PROGRAM, ""), (SUMS, "")]), said("v3", &[("Nyxara.zip", &sum)]),
            said("v2", &[("Nyxara.zip", "md5:1")]), said("v1", &[("Nyxara-source.zip", &sum), ("notes.txt", &sum)]), said("v0", &[]),
        ];
        let found = installable(&serde_json::to_vec(&list).unwrap()).unwrap();
        let names: Vec<(&str, &str)> = found.iter().map(|one| (one.version.as_str(), one.program().unwrap().name.as_str())).collect();
        assert_eq!(names, [("v4", PROGRAM), ("v3", "Nyxara.zip")]);
        assert_eq!((found[1].files[0].sum.clone(), found[1].page()), ("ab".repeat(32), format!("{PAGE}/tag/v3")));
        assert!(installable(b"{}").is_err() && installable(b"[]").unwrap().is_empty());
    }

    #[test]
    fn the_page_of_a_release_names_its_version() {
        let version = |page: &str| named(&Url::parse(page).unwrap()).map(|one| one.version);
        assert_eq!(version(&format!("{PAGE}/tag/v1.0.1")), Some("v1.0.1".into()));
        assert!(version(PAGE).is_none() && version(&format!("{PAGE}/tag/")).is_none() && named(&Url::parse("https://github.com/login").unwrap()).is_none());
    }

    #[test]
    fn every_known_checksum_counts() {
        let (one, two) = ("ab".repeat(32), "cd".repeat(32));
        let file = |name: &str, sum: &str| Offered { name: name.into(), address: String::new(), sum: sum.into() };
        let list = format!("{two}  Nyxara.exe\n");
        assert_eq!(expected(&file(PROGRAM, &one), Some(&list)).unwrap(), [one.clone(), two.clone()]);
        assert_eq!(expected(&file(PROGRAM, ""), Some(&list)).unwrap(), [two]);
        // the list of the archive's release only knows the program in it
        assert_eq!(expected(&file("Nyxara.zip", &one), Some(&list)).unwrap(), [one.clone()]);
        for (file, list) in [(file("Nyxara.zip", ""), Some(&list[..])), (file("Nyxara.zip", ""), None), (file(PROGRAM, ""), None), (file(PROGRAM, &one), Some("nothing"))] {
            assert!(expected(&file, list).is_err(), "{file:?}");
        }
    }

    #[test]
    fn the_program_comes_out_of_its_archive() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-unpack").unwrap();
        let (archive, target) = (holder.join("a.zip"), holder.join("new.exe"));
        let pack = |files: &[(&str, &str)]| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            for (name, text) in files {
                zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        };
        pack(&[("Nyxara/old/nyxara.exe", "old"), ("Nyxara/README.md", "read"), ("Nyxara/Nyxara.exe", "new")]);
        unpack(&archive, &target).unwrap();
        assert_eq!(disk::read(&target).unwrap(), b"new");
        pack(&[("README.md", "read"), ("NotNyxara.exe", "x")]);
        assert!(unpack(&archive, &target).is_err());
        disk::write(&archive, b"no archive").unwrap();
        assert!(unpack(&archive, &target).is_err());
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
