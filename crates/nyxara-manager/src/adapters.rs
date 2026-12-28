//! Runners as files: which program of the game a build has, and where it wants its mods. Anyone can add one as a JSON file.

use crate::config::GAME_EXE;
use crate::disk;
use crate::net::{self, Ask};
use crate::util::{read_json, safe_rel, text, write_json};
use anyhow::{anyhow, bail, Result};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

const REGISTRY: &str = "https://raw.githubusercontent.com/Aciseus/Nyxara/main/adapters/registry.json";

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
                    continue;                            // the last one is the community's list of adapters, not one of them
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

    /// Fetch the list that the community keeps. Returns how many there are.
    pub fn refresh_community(&self) -> Result<usize> {
        let ask = Ask { agent: "Nyxara", accept: "*/*", patience: Duration::from_secs(15), allowed: &|url| url.host_str() == Some("raw.githubusercontent.com") };
        let list: Value = serde_json::from_slice(&net::open(REGISTRY, ask)?.all(1_000_000)?)?;
        let items = list.get("adapters").and_then(Value::as_array).ok_or_else(|| anyhow!("Community adapter registry must contain an adapters list."))?;
        let mut seen = HashSet::new();
        for item in items {
            let one = Adapter::read(item, "registry.json")?.ok_or_else(|| anyhow!("registry.json: executable must be {GAME_EXE}"))?;
            if !seen.insert(one.id.clone()) {
                bail!("Duplicate community adapter id '{}'.", one.id);
            }
        }
        for item in items {
            write_json(self.own.join("community").join(format!("{}.json", text(item, "id").to_lowercase())), item)?;
        }
        Ok(items.len())
    }
}
