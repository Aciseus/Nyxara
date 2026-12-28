//! Copies of the user's own game program, so that a game update can be undone.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk;
use nyxara_manager::util::{self, read_json, sha256_file, write_json};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub hash: String,
    pub version: String,
    pub name: String,
    pub size: u64,
    pub saved: String,
    #[serde(skip)]
    pub path: PathBuf,
}

pub struct Vault {
    root: PathBuf,
    keep: usize,
}

impl Vault {
    pub fn new(root: PathBuf, keep: usize) -> Self {
        Self { root, keep: keep.max(1) }
    }

    /// The newest first.
    pub fn entries(&self) -> Vec<Saved> {
        let mut found: Vec<Saved> = disk::list(&self.root).unwrap_or_default().into_iter().filter_map(|folder| {
            let path = folder.join("game.exe");
            path.is_file().then(|| read_json::<Saved>(folder.join("info.json"))).flatten().map(|saved| Saved { path, ..saved })
        }).collect();
        found.sort_by(|one, two| two.saved.cmp(&one.saved));
        found
    }

    /// Keep a copy of the program. False when this version is there already.
    pub fn store(&self, exe: &Path, digest: &str, version: &str) -> Result<bool> {
        let folder = self.root.join(util::cut(digest, 16));
        let (copy, info) = (folder.join("game.exe"), folder.join("info.json"));
        if copy.is_file() && info.is_file() {
            return Ok(false);
        }
        disk::copy(exe, &copy)?;
        if sha256_file(&copy)? != digest {
            let _ = disk::remove_tree(&folder);
            bail!("The game executable changed while it was being backed up.");
        }
        write_json(info, &Saved { hash: digest.into(), version: version.into(), name: disk::name(exe), size: disk::size(exe)?, saved: util::now("%Y-%m-%d %H:%M:%S"), path: PathBuf::new() })?;
        for old in self.entries().iter().skip(self.keep) {
            let _ = disk::remove_tree(old.path.with_file_name(""));
        }
        Ok(true)
    }

    fn find(&self, digest: &str) -> Option<Saved> {
        self.entries().into_iter().find(|one| one.hash == digest)
    }

    pub fn forget(&self, digest: &str) -> Result<()> {
        self.find(digest).and_then(|one| one.path.parent().map(Path::to_path_buf)).map_or(Ok(()), disk::remove_tree)
    }

    pub fn restore(&self, digest: &str, exe: &Path) -> Result<Saved> {
        let entry = self.find(digest).ok_or_else(|| anyhow!("That backup no longer exists."))?;
        let name = disk::name(exe);
        if !entry.name.eq_ignore_ascii_case(&name) {
            bail!("That backup is for {}, not {name}.", entry.name);
        }
        if sha256_file(&entry.path)? != digest {
            bail!("That backup is damaged, so it was not restored.");
        }
        let fresh = exe.with_file_name(format!("{name}.nyxara-restore"));
        let done = disk::copy(&entry.path, &fresh).and_then(|()| {
            if sha256_file(&fresh)? != digest {
                bail!("The restored copy did not match the backup.");
            }
            disk::rename(&fresh, exe)
        });
        let _ = disk::remove(&fresh);
        done.map(|()| entry)
    }
}
