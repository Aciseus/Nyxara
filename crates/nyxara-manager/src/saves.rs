//! Save games of their own for each profile. Those of the game are always copied and checked before anything changes.

use nyxara_core::error::{bail, Result};
use nyxara_manager::disk;
use nyxara_manager::util::{self, is_within, sha256_file};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const LIMIT: u64 = 4 << 30;

pub struct SaveStore(PathBuf);

/// The folder, if it can hold save games. Switching profiles replaces it whole, so it must not overlap with a `protected` folder, nor
/// have one of `around` in it.
pub fn check_folder(folder: &Path, protected: &[PathBuf], around: &[PathBuf]) -> Result<PathBuf> {
    if !folder.is_dir() || disk::is_link(folder) {
        bail!("Choose the folder that holds your save games.");
    }
    if util::same_path(folder, util::home()) || util::resolve(folder).parent().is_none() {
        bail!("That folder is too broad. Choose the save folder itself.");
    }
    let real = |all: &[PathBuf]| all.iter().filter(|one| !one.as_os_str().is_empty()).cloned().collect::<Vec<_>>();
    if let Some(other) = real(protected).iter().find(|other| is_within(other, folder) || is_within(folder, other)).or(real(around).iter().find(|other| is_within(other, folder))) {
        bail!("The save folder cannot overlap with {}.", other.display());
    }
    Ok(folder.to_path_buf())
}

fn listing(folder: &Path) -> Result<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    for path in disk::walk(folder) {
        if disk::is_link(&path) {
            bail!("The save folder contains a link ({}), so it was left alone.", disk::name(&path));
        }
        found.insert(disk::below(&path, folder), sha256_file(&path)?);
    }
    Ok(found)
}

/// Copy to a folder beside the target, check every file, then put it in its place.
fn copy(from: &Path, to: &Path) -> Result<()> {
    if disk::walk(from).iter().filter_map(|path| disk::size(path).ok()).sum::<u64>() > LIMIT {
        bail!("The save folder is larger than 4 GB. Check that it is the right folder.");
    }
    let expected = listing(from)?;
    let beside = |mark: &str| to.with_file_name(format!("{}.nyxara-{mark}", disk::name(to)));
    let (fresh, old) = (beside("copy"), beside("before"));
    for left in [&fresh, &old] {
        let _ = disk::remove_tree(left);
    }
    disk::make_parent(to)?;
    let done = (|| {
        disk::copy_tree(from, &fresh)?;
        if listing(&fresh)? != expected {
            bail!("The save games could not be copied safely. Nothing was changed.");
        }
        if to.exists() {
            disk::rename(to, &old)?;                     // fails while a program has the folder open
        }
        disk::rename(&fresh, to)
    })();
    if done.is_err() {
        if old.exists() && !to.exists() {
            disk::rename(&old, to)?;
        }
        let _ = disk::remove_tree(&fresh);               // no second copy of the folder is left behind
        return done;
    }
    let _ = disk::remove_tree(&old);
    Ok(())
}

impl SaveStore {
    pub fn new(root: PathBuf) -> Self {
        Self(root)
    }

    fn slot(&self, profile: &str) -> PathBuf {
        let name = nyxara_manager::pattern!("[^A-Za-z0-9_-]+").replace_all(profile, "_").trim_matches('_').to_string();
        self.0.join(name).join(util::cut(&util::hex(profile), 24))
    }

    pub fn has(&self, profile: &str) -> bool {
        self.slot(profile).is_dir()
    }

    /// Keep the save games of the game for the profile `current`, then load those of `new`. A profile that has none yet carries on with
    /// the current ones.
    pub fn switch(&self, live: &Path, current: &str, new: &str) -> Result<bool> {
        if current == new {
            return Ok(false);
        }
        copy(live, &self.slot(current))?;
        if !self.has(new) {
            return Ok(false);
        }
        copy(&self.slot(new), live)?;
        Ok(true)
    }
}
