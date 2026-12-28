//! `mod.json`, what a mod says about itself, and the comparison of versions.
//!
//! ```json
//! {
//!   "id": "better-traffic",
//!   "name": "Better Traffic",
//!   "version": "1.2.0",
//!   "author": "someone",
//!   "description": "More varied vehicles.",
//!   "loader": "my-script-loader",
//!   "requires": ["core-lib >=2.0", {"id": "shared-assets", "version": ">=1.0,<2"}],
//!   "conflicts": ["old-traffic"],
//!   "game_builds": ["1.0.0.0", "<sha256 of the tested game program>"],
//!   "target_dir": "",
//!   "install": [{"from": "content", "to": "mods"}]
//! }
//! ```
//! Everything but `name` (or `id`) can be left out.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::records::Dependency;
use nyxara_manager::util::{safe_rel, slug};
use serde_json::{Map, Value};
use std::cmp::Ordering;

// ------------------------------------------------------------ versions
pub fn cmp_version(one: &str, two: &str) -> Ordering {
    let numbers = |version: &str| -> Vec<u128> { pattern!(r"\d+").find_iter(version).map(|found| found.as_str().parse().unwrap_or(u128::MAX)).collect() };
    let (mut one, mut two) = (numbers(one), numbers(two));
    let length = one.len().max(two.len());
    one.resize(length, 0);
    two.resize(length, 0);
    one.cmp(&two)
}

/// `wanted`: nothing, `*`, `1.2` or `>=1.0,<2.0`, where all parts have to fit.
pub fn satisfies(version: &str, wanted: &str) -> Result<bool> {
    let wanted = wanted.trim();
    if matches!(wanted, "" | "*") {
        return Ok(true);
    }
    for part in wanted.split(',') {
        let found = pattern!(r"^\s*(>=|<=|==|!=|>|<|=)?\s*(.+?)\s*$").captures(part).ok_or_else(|| anyhow!("bad version spec '{wanted}'"))?;
        let order = cmp_version(version, &found[2]);
        if !match found.get(1).map_or("==", |sign| sign.as_str()) {
            ">=" => order.is_ge(),
            "<=" => order.is_le(),
            ">" => order.is_gt(),
            "<" => order.is_lt(),
            "!=" => order.is_ne(),
            _ => order.is_eq(),
        } {
            return Ok(false);
        }
    }
    Ok(true)
}

// ------------------------------------------------------------ mod.json
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub loader: Option<String>,
    pub requires: Vec<Dependency>,
    pub conflicts: Vec<String>,
    /// Versions of the game it was tested with, by fingerprint or number.
    pub game_builds: Vec<String>,
    pub target_dir: String,
    pub install: Vec<Rule>,
    pub category: String,
    /// `owner/repo`, where updates are looked for.
    pub github: String,
    pub from_file: bool,
}

/// A value as words, the way people write it: `1.0` and `"1.0"` are the same version.
fn words(value: Option<&Value>, other: &str) -> String {
    match value {
        None | Some(Value::Null) => other.into(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    }
}

fn list_of_words(data: &Map<String, Value>, key: &str) -> Result<Vec<String>> {
    match data.get(key) {
        None => Ok(Vec::new()),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| anyhow!("'{key}' must be a list of strings")),
    }
}

fn dependency(item: &Value) -> Result<Dependency> {
    match item {
        Value::Object(item) => {
            let id = item.get("id").and_then(Value::as_str).ok_or_else(|| anyhow!("requires entry needs an 'id'"))?;
            Ok(Dependency { id: id.to_lowercase(), version: words(item.get("version"), "") })
        }
        Value::String(text) => {
            let found = pattern!(r"^\s*([A-Za-z0-9._-]+)\s*(.*)$").captures(text).ok_or_else(|| anyhow!("bad requires entry: '{text}'"))?;
            Ok(Dependency { id: found[1].to_lowercase(), version: found[2].trim().into() })
        }
        _ => bail!("bad requires entry: {item}"),
    }
}

/// A folder from a manifest, or nothing for the top.
fn folder(text: &str) -> Result<String> {
    let text = text.trim_matches(['/', '\\', ' ']);
    if text.is_empty() { Ok(String::new()) } else { safe_rel(text) }
}

impl Manifest {
    pub fn named(name: &str) -> Self {
        Self { id: slug(name), name: name.into(), version: "0".into(), ..Self::default() }
    }

    pub fn read(data: &Value, other_name: &str) -> Result<Self> {
        let data = data.as_object().ok_or_else(|| anyhow!("mod.json must contain a JSON object"))?;
        let given = |key: &str| Some(words(data.get(key), "")).filter(|text| !text.is_empty());
        let name = given("name").or_else(|| given("id")).unwrap_or_else(|| other_name.into()).trim().to_string();
        let id = given("id").unwrap_or_else(|| slug(&name)).to_lowercase();
        if !pattern!(r"^[a-z0-9][a-z0-9._-]{0,63}$").is_match(&id) {
            bail!("invalid mod id '{id}' (use a-z 0-9 . _ -)");
        }
        let requires: Vec<Dependency> = match data.get("requires") {
            None => Vec::new(),
            Some(all) => all.as_array().ok_or_else(|| anyhow!("'requires' must be a list"))?.iter().map(dependency).collect::<Result<_>>()?,
        };
        for one in &requires {
            satisfies("0", &one.version)?;               // says when it cannot be read
        }
        let mut install = Vec::new();
        let rules = match data.get("install") {
            None => &[][..],
            Some(all) => all.as_array().ok_or_else(|| anyhow!("'install' must be a list"))?,
        };
        for rule in rules {
            let (Some(from), Some(to)) = (rule.get("from"), rule.get("to")) else { bail!("each 'install' rule needs 'from' and 'to'") };
            let place = |value| folder(&words(Some(value), "")).map_err(|error| anyhow!("install rule: {error}"));
            install.push(Rule { from: place(from)?, to: place(to)? });
        }
        let category = words(data.get("category"), "").trim().to_lowercase();
        Ok(Self {
            id, name, version: words(data.get("version"), "0"), author: words(data.get("author"), ""), description: words(data.get("description"), ""),
            loader: given("loader"), requires, conflicts: list_of_words(data, "conflicts")?.iter().map(|one| one.to_lowercase()).collect(),
            game_builds: list_of_words(data, "game_builds")?, target_dir: folder(&words(data.get("target_dir"), "")).map_err(|error| anyhow!("target_dir: {error}"))?,
            install, category: category.chars().next().map(|first| first.to_uppercase().collect::<String>() + &category[first.len_utf8()..]).unwrap_or_default(),
            github: words(data.get("github"), "").trim().into(), from_file: true,
        })
    }
}
