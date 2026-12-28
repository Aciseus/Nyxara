//! Runners as files: which program of the game a build has, and where it wants its mods. Anyone can add one as a JSON file.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::config::GAME_EXE;
use nyxara_manager::disk;
use nyxara_manager::util::{read_json, safe_rel, text};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adapter {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub plugin_dir: String,
    pub script_dir: String,
    pub archive_dir: String,
    pub cache_dir: String,
    pub launch_args: Vec<String>,
}

impl Adapter {
    /// Nothing for an adapter that is made for a game file which Nyxara does not accept.
    pub fn read(data: &Value, file: &str) -> Result<Option<Self>> {
        if !data.is_object() {
            bail!("{file}: adapter must be a JSON object");
        }
        let id = text(data, "id").to_lowercase();
        if !pattern!(r"^[a-z0-9][a-z0-9._-]{0,47}$").is_match(&id) {
            bail!("{file}: invalid adapter id '{id}'");
        }
        let name = text(data, "name").trim();
        if name.is_empty() {
            bail!("{file}: adapter name is required");
        }
        if text(data, "executable") != GAME_EXE {
            return Ok(None);
        }
        let folder = |key: &str| -> Result<String> {
            let value = match data.get(key) {
                None => "",
                Some(value) => value.as_str().ok_or_else(|| anyhow!("{file}: {key} must be a relative path"))?,
            }.trim_matches(['/', '\\', ' ']);
            if value.is_empty() { Ok(String::new()) } else { safe_rel(value) }
        };
        let launch_args = data.get("launch_args").map_or(Ok(Vec::new()), |all| serde_json::from_value(all.clone())).map_err(|_| anyhow!("{file}: launch_args must be a list of strings"))?;
        Ok(Some(Self {
            id, name: name.into(), executable: GAME_EXE.into(), plugin_dir: folder("plugin_dir")?, script_dir: folder("script_dir")?, archive_dir: folder("archive_dir")?,
            cache_dir: folder("cache_dir")?, launch_args,
        }))
    }
}

pub struct AdapterStore {
    own: PathBuf,
    shipped: PathBuf,
}

impl AdapterStore {
    pub fn new(own: PathBuf, shipped: PathBuf) -> Result<Self> {
        disk::make_dir(own.join("community"))?;
        Ok(Self { own, shipped })
    }

    pub fn all(&self) -> Result<IndexMap<String, Adapter>> {
        let mut found = IndexMap::new();
        for folder in [self.shipped.clone(), self.own.join("community"), self.own.clone()] {
            for path in disk::list(folder).unwrap_or_default() {
                let name = disk::name(&path);
                if disk::ending(&path) != ".json" || name.eq_ignore_ascii_case("registry.json") {
                    continue;                            // a list of adapters that older versions had, not one of them
                }
                let data: Value = read_json(&path).ok_or_else(|| anyhow!("Could not load adapter {}", path.display()))?;
                if let Some(one) = Adapter::read(&data, &name).map_err(|error| anyhow!("Could not load adapter {}: {error}", path.display()))? {
                    found.insert(one.id.clone(), one);
                }
            }
        }
        if found.is_empty() {
            bail!("No game adapters found in {} or {}", self.shipped.display(), self.own.display());
        }
        Ok(found)
    }

    pub fn get(&self, id: &str) -> Result<Adapter> {
        self.all()?.swap_remove(id).ok_or_else(|| anyhow!("Unknown game adapter '{id}'"))
    }

    /// The adapter with this name, or the first one there is.
    pub fn known(&self, id: &str) -> Result<Adapter> {
        let mut all = self.all()?;
        Ok(all.swap_remove(id).unwrap_or_else(|| all.swap_remove_index(0).map(|(_, one)| one).unwrap_or_default()))
    }
}
