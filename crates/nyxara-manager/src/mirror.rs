//! Keeps the list of mods the same as the mods folder of the program that runs the game.
//!
//! A mod that somebody put there without Nyxara joins the list where it stands: Nyxara keeps a copy, notes which files belong to it, and
//! leaves the folder as it is. From then on it can be switched off, ordered and taken out like every other mod.

use nyxara_core::error::{bail, Result};
use nyxara_manager::deployer::{MODS, VISE};
use nyxara_manager::disk;
use nyxara_manager::found::{is_library, needed_in, with_settings, Found, State as FoundState};
use nyxara_manager::ingestion::Request;
use nyxara_manager::library::BESIDE_DLLS;
use nyxara_manager::manager::Manager;
use nyxara_manager::places::Layout;
use nyxara_manager::records::Mod;
use nyxara_manager::util::{self, file_hash, sha256_file, slug, token};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// One project, shown as one mod. The first one's version is the one that counts.
const HOOK: [&str; 2] = ["vicehook.dll", "vicemenu.asi"];

fn is_plugin(path: impl AsRef<Path>) -> bool {
    matches!(disk::ending(path).as_str(), ".asi" | ".dll")
}

/// Changes when a file is put into the mods folder, replaced or taken away.
pub fn mark(folder: &Path) -> Vec<(PathBuf, u64, i64)> {
    fn look(folder: &Path, level: usize, rows: &mut Vec<(PathBuf, u64, i64)>) {
        for path in disk::list(folder).unwrap_or_default() {
            let Ok(about) = path.metadata() else { continue };
            if about.is_file() {
                rows.push((path, about.len(), disk::changed(&about)));
            } else if level < 4 && !disk::is_link(&path) && (level > 0 || disk::name(&path).eq_ignore_ascii_case("scripts")) {
                look(&path, level + 1, rows);
            }
        }
    }
    let mut rows = Vec::new();
    look(folder, 0, &mut rows);
    rows
}

/// The version that a plugin carries in itself, such as 1.2.0. Empty when its author left it out. Nothing is run.
pub fn plugin_version(path: &Path) -> String {
    let wide: Vec<u8> = "VS_VERSION_INFO".bytes().flat_map(|letter| [letter, 0]).collect();
    let find = |data: &[u8], part: &[u8]| data.windows(part.len()).position(|window| window == part);
    let numbers = || {
        let data = std::fs::read(path).ok()?;
        let rest = &data[find(&data, &wide)?..];
        let fixed = &rest[find(&rest[..rest.len().min(80)], b"\xbd\x04\xef\xfe")?..];
        let number = |at: usize| Some(u32::from_le_bytes(fixed.get(at..at + 4)?.try_into().ok()?));
        let (high, low) = (number(8)?, number(12)?);
        Some(vec![high >> 16, high & 0xFFFF, low >> 16, low & 0xFFFF])
    };
    let mut parts = numbers().filter(|parts| parts.iter().any(|part| *part != 0)).unwrap_or_default();
    while parts.len() > 2 && parts.last() == Some(&0) {
        parts.pop();
    }
    parts.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

/// GitHub projects that are named inside a plugin or script.
pub fn projects_in(path: &Path) -> HashSet<String> {
    if disk::size(path).map_or(true, |size| size > 64 << 20) {
        return HashSet::new();
    }
    let data = disk::read(path).unwrap_or_default();
    static LINK: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| regex::bytes::Regex::new(r"(?-u)github\.com[/:]([A-Za-z0-9-]{1,39}/[A-Za-z0-9._-]{1,80})").expect("a pattern of Nyxara"));
    LINK.captures_iter(&data).map(|found| {
        let name = String::from_utf8_lossy(&found[1]).into_owned();
        name.strip_suffix(".git").unwrap_or(&name).trim_end_matches('.').to_lowercase()
    }).collect()
}

/// What was different in the mods folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub new: Vec<String>,
    pub gone: Vec<String>,
    pub changed: bool,
}

/// What the files of a mod are, whatever capitals they have.
fn prints(files: impl Iterator<Item = (String, String)>) -> BTreeMap<String, String> {
    files.map(|(rel, sha)| (rel.to_lowercase(), sha)).collect()
}

impl Manager {
    /// Whether the files of this mod came from the mods folder itself.
    fn by_hand(&self, one: &Mod) -> bool {
        one.adopted.unwrap_or_else(|| {                  // how older versions took such files over
            let holder = Path::new(&one.source).parent();
            one.origin.is_empty() && holder.is_some_and(|holder| holder.parent() == Some(&self.paths.tmp()) && disk::name(holder).starts_with("tmp"))
        })
    }

    /// Out of the list. Files in the mods folder are not touched.
    fn drop_mod(&self, id: &str, keep_copy: bool) -> Result<()> {
        for entry in self.state.journal()?.iter().filter(|entry| entry.mod_id == id) {
            self.state.journal_remove(entry.seq)?;
        }
        let files = self.paths.files(id);
        if keep_copy && files.is_dir() {
            disk::copy_tree(&files, &self.paths.quarantine().join(format!("{}_{id}", util::now("%Y%m%d_%H%M%S"))))?;
        }
        self.remove_mod(id)
    }

    /// Before another launcher is chosen: mods that were put into this mods folder by hand stay in it, as they are.
    pub(crate) fn leave_mods_folder(&self) -> Result<()> {
        let inside: HashSet<String> = self.state.journal()?.into_iter().filter(|entry| entry.rel.starts_with(MODS)).map(|entry| entry.mod_id).collect();
        self.mods()?.iter().filter(|(id, one)| inside.contains(*id) && self.by_hand(one)).try_for_each(|(id, _)| self.drop_mod(id, false))
    }

    /// Write down which files in the mods folder belong to this mod. Returns how many there are.
    fn note_files(&self, one: &Mod) -> Result<usize> {
        let there: HashSet<String> = self.state.journal()?.iter().map(|entry| entry.rel.to_lowercase()).collect();
        let (run, mut count) = (token(12), 0);
        for (rel, file) in &one.files {
            let place = format!("{MODS}{rel}");
            let path = self.place(&place)?;
            if !there.contains(&place.to_lowercase()) && path.is_file() && file_hash(&path, &file.hash_algorithm, &self.state)? == file.sha {
                self.state.journal_mark(self.state.journal_add(&run, &place, &one.id, &file.sha, None, &file.hash_algorithm)?, "done")?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// Make a mod of what lies in the mods folder, without moving anything there. Returns its name.
    fn take(&self, item: &Found, partners: &[&Path]) -> Result<String> {
        let (path, plugin) = (item.path.as_path(), is_plugin(&item.file));
        let own = if path.is_file() { disk::stem(path) } else { disk::name(path) };
        let name = if partners.is_empty() { own.clone() } else { "ViceHook".into() };
        let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
        let folder = holder.join(&name);
        let to = if plugin { folder.clone() } else { folder.join("scripts").join(own) };
        let all = || std::iter::once(path).chain(partners.iter().copied());
        if path.is_dir() {
            disk::copy_tree(path, &to)?;
        } else {
            for part in all().flat_map(|one| if plugin { with_settings(one) } else { vec![one.into()] }) {
                disk::copy(&part, to.join(disk::name(&part)))?;
            }
        }
        let (mods, inside) = (self.mods()?, self.state.journal()?.into_iter().map(|entry| entry.mod_id).collect::<HashSet<_>>());
        let now = prints(disk::walk(&folder).iter().map(|file| Ok((disk::below(file, &folder), sha256_file(file)?))).collect::<Result<Vec<_>>>()?.into_iter());
        // a mod of the list that was switched off and put back by hand
        let same = mods.values().find(|one| !inside.contains(&one.id) && prints(one.files.iter().map(|(rel, file)| (rel.clone(), file.sha.clone()))) == now);
        let record = match same {
            Some(one) => one.clone(),
            None => {
                let (start, mut number) = (slug(&name), 2);
                let mut id = start.clone();
                while mods.get(&id).is_some_and(|one| inside.contains(&id) || !self.by_hand(one)) {
                    id = format!("{start}-{number}");
                    number += 1;
                }
                let mut one = self.add_mod(Request { keep_id: &id, choice: Some(Vec::new()), ..Request::new(&folder) })?;
                one.adopted = Some(true);
                if let Some(version) = all().filter(|_| plugin && matches!(one.version.as_str(), "" | "0")).map(plugin_version).find(|version| !version.is_empty()) {
                    one.version = version;
                }
                if !partners.is_empty() || HOOK.contains(&disk::name(path).to_lowercase().as_str()) {
                    one.category = "Tools".into();
                    if one.github.is_empty() { one.github = nyxara_manager::ready::HOOK_REPO.into(); }
                }
                self.state.save_mod(&one)?;
                one
            }
        };
        if self.note_files(&record)? == 0 {
            if same.is_none() { self.remove_mod(&record.id)?; }
            bail!("{name} changed while it was being read.");
        }
        self.set_enabled(&record.id, true)?;
        Ok(record.name)
    }

    /// Files of a mod that were replaced or changed where they are used are the ones that count.
    pub(crate) fn read_back(&self, one: &mut Mod, vise_too: bool) -> Result<bool> {
        let (mut changed, folder) = (false, self.paths.files(&one.id));
        let layout = Layout::of(one.files.keys().map(String::as_str), |rel| Some(folder.join(rel)));
        for entry in self.state.journal()?.into_iter().filter(|entry| entry.mod_id == one.id && entry.status == "done" && (entry.rel.starts_with(MODS) || vise_too && entry.rel.starts_with(VISE))) {
            let (path, spot) = (self.place(&entry.rel)?, entry.rel.to_lowercase());
            let rel = one.files.keys().find(|rel| format!("{MODS}{rel}").to_lowercase() == spot
                || self.target(rel, &HashSet::new(), Some(&folder.join(rel)), &layout).is_ok_and(|place| place.to_lowercase() == spot)).cloned();
            let Some(rel) = rel.filter(|rel| path.is_file() && one.files[rel].sha == entry.sha) else { continue };
            if file_hash(&path, &entry.hash_algorithm, &self.state)? == entry.sha {
                continue;
            }
            let copy = folder.join(&rel);
            let fresh = copy.with_file_name(format!("{}.new", disk::name(&copy)));
            disk::copy(&path, &fresh)?;
            util::replace_with(&fresh, &copy)?;
            let sha = sha256_file(&copy)?;
            if let Some(file) = one.files.get_mut(&rel) {
                (file.sha, file.hash_algorithm, file.size) = (sha.clone(), "sha256".into(), disk::size(&copy)?);
            }
            if is_plugin(&rel) {
                let version = plugin_version(&copy);
                if !version.is_empty() { one.version = version; }
            }
            self.state.journal_remove(entry.seq)?;
            self.state.journal_mark(self.state.journal_add(&token(12), &entry.rel, &one.id, &sha, entry.backup.as_deref(), "sha256")?, "done")?;
            changed = true;
        }
        if changed { self.state.save_mod(one)?; }
        Ok(changed)
    }

    /// Bring the list in line with what is in the mods folder at the moment.
    pub fn sync_mods_folder(&self) -> Result<Changes> {
        let _only = self.alone();
        let mut out = Changes::default();
        // while the game runs without mods, the folder is hidden
        let Some(folder) = self.settings().mods().filter(|folder| folder.is_dir() && !self.paths.set_aside().exists()) else { return Ok(out) };
        let needed = needed_in(&folder);
        for (id, mut one) in self.mods()?.into_iter().filter(|(_, one)| self.by_hand(one)) {
            if !one.files.is_empty() && one.files.keys().all(|rel| rel.to_lowercase().ends_with(".dll") && !rel.contains('/') && is_library(Path::new(rel), &needed)) {
                for rel in one.files.keys().filter(|rel| !folder.join(rel).exists()) {
                    disk::copy(self.paths.files(&id).join(rel), folder.join(rel))?;      // it belongs to another mod, which needs it to be there
                }
                self.drop_mod(&id, false)?;
                out.changed = true;
                continue;
            }
            if one.adopted.is_none() {
                one.adopted = Some(true);
                if let Some(plugin) = one.files.keys().find(|rel| is_plugin(rel)).filter(|_| matches!(one.version.as_str(), "" | "0")) {
                    let version = plugin_version(&self.paths.files(&id).join(plugin));
                    if !version.is_empty() { one.version = version; }
                }
                self.state.save_mod(&one)?;
                out.changed = true;
            }
            let places = self.state.journal()?.iter().filter(|entry| entry.mod_id == id).map(|entry| self.place(&entry.rel)).collect::<Result<Vec<_>>>()?;
            if places.is_empty() {
                continue;
            }
            if !places.iter().any(|path| path.exists()) {
                self.drop_mod(&id, true)?;
                self.log(&format!("{} was taken out of the mods folder by hand. A copy is kept in {}", one.name, self.paths.quarantine().display()));
                out.gone.push(one.name);
            } else if self.read_back(&mut one, false)? {
                out.changed = true;
            }
        }
        let name = |item: &Found| disk::name(&item.path).to_lowercase();
        let mut items = self.scan_found()?;
        items.retain(|item| item.in_mods && item.state == FoundState::Good && !BESIDE_DLLS.contains(&name(item).as_str()));
        let hook: Vec<Found> = HOOK.iter().filter_map(|part| items.iter().find(|item| name(item) == *part).cloned()).collect();
        let partners: Vec<&Path> = hook.iter().skip(1).map(|item| item.path.as_path()).collect();
        items.retain(|item| !partners.contains(&item.path.as_path()));
        for item in &items {
            match self.take(item, if hook.first() == Some(item) { &partners } else { &[] }) {
                Ok(name) => out.new.push(name),
                Err(error) => self.warn(&format!("{} could not be added to the list: {error}", item.name)),
            }
        }
        out.changed |= !out.new.is_empty() || !out.gone.is_empty();
        Ok(out)
    }
}
