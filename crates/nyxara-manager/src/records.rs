//! What Nyxara writes down about a mod.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

fn no(value: &bool) -> bool {
    !value
}

fn sha256() -> String {
    "sha256".into()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dependency {
    pub id: String,
    pub version: String,
}

/// One file of a mod, as it lies in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModFile {
    pub kind: String,
    #[serde(alias = "digest")]
    pub sha: String,
    #[serde(default = "sha256")]
    pub hash_algorithm: String,
    pub size: u64,
    pub risk: String,
    pub risk_details: String,
    /// Opened for editing through Nyxara, so it may differ from what was installed.
    #[serde(skip_serializing_if = "no")]
    pub user_edited: bool,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub loader: Option<String>,
    pub requires: Vec<Dependency>,
    pub conflicts: Vec<String>,
    pub game_builds: Vec<String>,
    pub compatible_builds: Vec<String>,
    pub files: IndexMap<String, ModFile>,
    pub docs: Vec<String>,
    pub thumbnail: Option<String>,
    pub has_scripts: bool,
    pub category: String,
    #[serde(skip_serializing_if = "no")]
    pub category_chosen: bool,
    pub github: String,
    pub choice: Vec<String>,
    pub inferred: bool,
    pub source: String,
    pub added: String,
    /// What the page or project said that it came from: title, author, summary, url, repo, tag.
    #[serde(deserialize_with = "or_empty")]
    pub origin: Map<String, Value>,
    pub pinned: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub adapter_id: String,
    /// Whether its files were put into the mods folder by hand. Older versions did not note that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted: Option<bool>,
    /// The version before the last update.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<Box<Mod>>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

fn or_empty<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Map<String, Value>, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

impl Mod {
    pub fn origin(&self, key: &str) -> &str {
        self.origin.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// The name that this mod gives to a file, whatever capitals are asked for.
    pub fn file_like(&self, key: &str) -> Option<&str> {
        self.files.keys().find(|rel| rel.to_lowercase() == key).map(String::as_str)
    }
}
