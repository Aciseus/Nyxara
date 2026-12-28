//! Profiles: which mods are on, and in which order they load. Each is a file in `profiles`.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk;
use nyxara_manager::records::Mod;
use nyxara_manager::util::{read_json, write_json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub enabled: bool,
}

/// Which mod's version of each difference in a file is used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    /// Fingerprints of the files that were compared, sorted.
    pub sha: Vec<String>,
    pub picked: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Profile {
    pub name: String,
    pub notes: String,
    pub runner_id: String,
    pub launch_args: Option<Vec<String>>,
    /// Files whose changes by several mods are combined.
    pub merges: Vec<String>,
    pub picks: BTreeMap<String, Pick>,
    /// In load order.
    pub mods: Vec<Entry>,
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), notes: String::new(), runner_id: "scarlett".into(), launch_args: None, merges: Vec::new(), picks: BTreeMap::new(), mods: Vec::new() }
    }

    pub fn set_enabled(&mut self, id: &str, on: bool) {
        if let Some(entry) = self.mods.iter_mut().find(|entry| entry.id == id) {
            entry.enabled = on;
        }
    }

    pub fn shift(&mut self, id: &str, by: i64) {
        if let Some(at) = self.mods.iter().position(|entry| entry.id == id) {
            let to = (at as i64 + by).clamp(0, self.mods.len() as i64 - 1) as usize;
            let entry = self.mods.remove(at);
            self.mods.insert(to, entry);
        }
    }

    /// Puts the mods in this order. Those that are not named keep theirs, after them.
    pub fn reorder(&mut self, ids: &[String]) {
        let place = |entry: &Entry| ids.iter().position(|id| *id == entry.id).unwrap_or(ids.len());
        self.mods.sort_by_key(place);
    }
}

/// A profile as others get it.
#[derive(Clone, Debug, Deserialize)]
struct Shared {
    #[serde(default = "imported")]
    name: String,
    #[serde(default)]
    notes: String,
    #[serde(default = "scarlett")]
    runner_id: String,
    #[serde(default)]
    launch_args: Option<Vec<String>>,
    mods: Vec<Entry>,
}

fn imported() -> String {
    "imported".into()
}

fn scarlett() -> String {
    "scarlett".into()
}

pub struct ProfileStore(PathBuf);

impl ProfileStore {
    pub fn new(folder: PathBuf) -> Result<Self> {
        disk::make_dir(&folder)?;
        Ok(Self(folder))
    }

    pub fn file(&self, name: &str) -> Result<PathBuf> {
        if !pattern!(r"^[A-Za-z0-9][A-Za-z0-9 _.-]{0,47}$").is_match(name) {
            bail!("Invalid profile name '{name}'");
        }
        Ok(self.0.join(format!("{name}.json")))
    }

    pub fn names(&self) -> Vec<String> {
        let mut found: Vec<String> = disk::list(&self.0).unwrap_or_default().iter().filter(|path| disk::ending(path) == ".json").map(disk::stem).collect();
        found.sort();
        if found.is_empty() { vec!["default".into()] } else { found }
    }

    pub fn load(&self, name: &str) -> Result<Profile> {
        let raw: Value = read_json(self.file(name)?).unwrap_or_else(|| json!({}));
        let raw = raw.as_object().ok_or_else(|| anyhow!("Invalid profile data for '{name}'"))?;
        fn part<T: serde::de::DeserializeOwned + Default>(raw: &Map<String, Value>, key: &str, name: &str) -> Result<T> {
            raw.get(key).map_or(Ok(T::default()), |value| serde_json::from_value(value.clone()).map_err(|_| anyhow!("Invalid {key} in profile '{name}'")))
        }
        let runner_id: Option<String> = part(raw, "runner_id", name)?;
        if raw.contains_key("runner_id") && runner_id.as_deref().unwrap_or("").is_empty() {
            bail!("Invalid runner_id in profile '{name}'");
        }
        let picks: BTreeMap<String, Value> = part(raw, "picks", name).unwrap_or_default();
        Ok(Profile {
            name: name.into(), notes: part(raw, "notes", name).unwrap_or_default(), runner_id: runner_id.unwrap_or_else(scarlett),
            launch_args: part(raw, "launch_args", name)?, merges: part(raw, "merges", name)?, mods: part(raw, "mods", name)?,
            picks: picks.into_iter().filter_map(|(key, pick)| Some((key, serde_json::from_value(pick).ok()?))).collect(),
        })
    }

    /// The profile with exactly the mods that are installed. New ones are at its end, switched off.
    pub fn load_with(&self, name: &str, mods: &IndexMap<String, Mod>) -> Result<Profile> {
        let mut profile = self.load(name)?;
        profile.mods.retain(|entry| mods.contains_key(&entry.id));
        let mut new: Vec<&String> = mods.keys().filter(|id| !profile.mods.iter().any(|entry| entry.id == **id)).collect();
        new.sort();
        profile.mods.extend(new.into_iter().map(|id| Entry { id: id.clone(), enabled: false }));
        Ok(profile)
    }

    pub fn save(&self, profile: &Profile) -> Result<()> {
        write_json(self.file(&profile.name)?, profile)
    }

    pub fn create(&self, name: &str, like: Option<&str>) -> Result<Profile> {
        if self.file(name)?.exists() {
            bail!("Profile '{name}' already exists");
        }
        let mut profile = like.map_or(Ok(Profile::new(name)), |like| self.load(like))?;
        profile.name = name.into();
        self.save(&profile)?;
        Ok(profile)
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        if name == "default" {
            bail!("The default profile cannot be deleted");
        }
        disk::remove(self.file(name)?)
    }

    pub fn remove_mod_everywhere(&self, id: &str) -> Result<()> {
        for name in self.names() {
            let mut profile = self.load(&name)?;
            profile.mods.retain(|entry| entry.id != id);
            self.save(&profile)?;
        }
        Ok(())
    }

    /// A profile that can be given to others, with the names and versions of its mods so that they know what to install.
    pub fn export(&self, name: &str, to: &Path, mods: &IndexMap<String, Mod>) -> Result<()> {
        let profile = self.load(name)?;
        let rows: Vec<Value> = profile.mods.iter().map(|entry| {
            let empty = IndexMap::new();
            let (known, files) = (mods.get(&entry.id), mods.get(&entry.id).map_or(&empty, |one| &one.files));
            json!({"id": entry.id, "enabled": entry.enabled, "name": known.map_or(&entry.id, |one| &one.name), "version": known.map_or("?", |one| &one.version),
                   "sha256": files.iter().filter(|(_, file)| file.hash_algorithm == "sha256").map(|(rel, file)| (rel.clone(), json!(file.sha))).collect::<Map<_, _>>(),
                   "fingerprints": files.iter().map(|(rel, file)| (rel.clone(), json!({"algorithm": file.hash_algorithm, "digest": file.sha}))).collect::<Map<_, _>>()})
        }).collect();
        write_json(to, &json!({"format": "g6pack", "name": profile.name, "notes": profile.notes, "runner_id": profile.runner_id, "launch_args": profile.launch_args, "mods": rows}))
    }

    pub fn import(&self, from: &Path) -> Result<String> {
        let shared: Shared = read_json(from).ok_or_else(|| anyhow!("Not a profile file"))?;
        if shared.runner_id.is_empty() {
            bail!("Not a profile file");
        }
        let (mut name, mut number) = (shared.name.clone(), 2);
        while self.file(&name)?.exists() {
            name = format!("{} {number}", shared.name);
            number += 1;
        }
        self.save(&Profile { notes: shared.notes, runner_id: shared.runner_id, launch_args: shared.launch_args, mods: shared.mods, ..Profile::new(&name) })?;
        Ok(name)
    }
}
