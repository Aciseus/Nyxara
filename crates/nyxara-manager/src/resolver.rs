//! Load order, dependencies, versions, loaders, and files that several mods bring. Nothing in here touches a file.

use indexmap::IndexMap;
use nyxara_core::error::{bail, Result};
use nyxara_manager::config::{Build, Settings};
use nyxara_manager::ingestion::DEPLOYABLE;
use nyxara_manager::library::is_hook;
use nyxara_manager::manifest::satisfies;
use nyxara_manager::profiles::Entry;
use nyxara_manager::records::Mod;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub level: Level,
    pub code: &'static str,
    pub message: String,
    pub id: String,
}

/// What the mods that are on amount to. Files are named in small letters, because Windows does not tell capitals apart.
#[derive(Clone, Debug, Default)]
pub struct Resolution {
    /// The mods that are on, in load order.
    pub order: Vec<String>,
    pub issues: Vec<Issue>,
    /// The mod that a file comes from in the end, and how that one spells it.
    pub winners: BTreeMap<String, String>,
    pub rels: HashMap<String, String>,
    /// Files that several mods bring. The last mod wins.
    pub conflicts: BTreeMap<String, Vec<String>>,
    /// Mods whose scripts are held back.
    pub blocked_scripts: HashSet<String>,
}

impl Resolution {
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|issue| issue.level == Level::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|issue| issue.level == Level::Warn)
    }

    fn add(&mut self, level: Level, code: &'static str, message: String, id: &str) {
        self.issues.push(Issue { level, code, message, id: id.into() });
    }
}

/// Whether the game changed since its clean state was noted, and nobody said that this script mod works with the new version.
pub fn script_blocked(one: &Mod, settings: &Settings, build: &Build) -> bool {
    one.has_scripts && settings.hold_back_scripts_on_update && !settings.build_hash.is_empty() && !build.hash.is_empty() && build.hash != settings.build_hash
        && !one.compatible_builds.iter().chain(&one.game_builds).any(|tested| *tested == build.hash || *tested == build.version)
}

/// `loader_there` says whether a loader is installed, or nothing when it is not known.
pub fn resolve(mods: &IndexMap<String, Mod>, entries: &[Entry], settings: &Settings, build: &Build, loader_there: impl Fn(&str) -> Option<bool>) -> Resolution {
    let mut res = Resolution { order: entries.iter().filter(|entry| entry.enabled && mods.contains_key(&entry.id)).map(|entry| entry.id.clone()).collect(), ..Default::default() };
    let place: HashMap<String, usize> = res.order.iter().enumerate().map(|(at, id)| (id.clone(), at)).collect();
    let mut told = HashSet::new();
    for id in res.order.clone() {
        let one = &mods[&id];
        for need in &one.requires {
            let name = &need.id;
            match (mods.get(name), place.get(name)) {
                (None, _) => res.add(Level::Error, "dep-missing", format!("requires '{name}' which is not installed"), &id),
                (_, None) => res.add(Level::Error, "dep-disabled", format!("requires '{name}' but it is disabled"), &id),
                (Some(there), Some(at)) => if !satisfies(&there.version, &need.version).unwrap_or(false) {
                    res.add(Level::Error, "dep-version", format!("requires {name} {} but {} is installed", need.version, there.version), &id);
                } else if at > &place[&id] {
                    res.add(Level::Warn, "dep-order", format!("loads before its dependency '{name}' (use Auto-sort)"), &id);
                },
            }
        }
        for other in one.conflicts.iter().filter(|other| place.contains_key(*other)) {
            let mut pair = [id.clone(), other.clone()];
            pair.sort();
            if told.insert(pair) {
                res.add(Level::Error, "declared-conflict", format!("declares a conflict with enabled mod '{other}'"), &id);
            }
        }
        if let Some(loader) = one.loader.as_deref().filter(|name| !name.is_empty()) {
            match loader_there(loader) {
                None => res.add(Level::Warn, "loader-unknown", format!("needs loader '{loader}' which is not configured (see Settings)"), &id),
                Some(false) => res.add(Level::Error, "loader-missing", format!("loader '{loader}' not found in the game folder"), &id),
                Some(true) => {}
            }
        }
        if script_blocked(one, settings, build) {
            res.blocked_scripts.insert(id.clone());
            res.add(Level::Warn, "script-held", "game build changed: script files held back until marked compatible".into(), &id);
        } else if !one.game_builds.is_empty() && !build.hash.is_empty() && !one.game_builds.contains(&build.hash) && !one.game_builds.contains(&build.version)
            && !one.compatible_builds.contains(&build.hash) {
            res.add(Level::Info, "build-untested", "not listed as tested on this game build".into(), &id);
        }
    }
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in &res.order {
        for (rel, _) in mods[id].files.iter().filter(|(_, file)| DEPLOYABLE.contains(&file.kind.as_str())) {
            let key = rel.to_lowercase();
            owners.entry(key.clone()).or_default().push(id.clone());
            res.rels.insert(key, rel.clone());
        }
    }
    res.winners = owners.iter().map(|(key, ids)| (key.clone(), ids[ids.len() - 1].clone())).collect();
    res.conflicts = owners.into_iter().filter(|(_, ids)| ids.len() > 1).collect();
    let mut pairs: BTreeMap<(String, String), usize> = BTreeMap::new();
    for ids in res.conflicts.values() {
        for loser in &ids[..ids.len() - 1] {
            *pairs.entry((loser.clone(), ids[ids.len() - 1].clone())).or_default() += 1;
        }
    }
    for ((loser, winner), count) in pairs {
        res.add(Level::Info, "file-conflict", format!("{count} file(s) overridden by '{winner}' (loads later)"), &loser);
    }
    res
}

/// Other mods run on it, so it belongs at the top of the list.
pub fn is_framework(one: &Mod) -> bool {
    let names: Vec<String> = one.files.keys().map(|rel| rel.to_lowercase()).collect();
    names.iter().any(|name| !name.strip_prefix("mods/").unwrap_or(name).contains('/') && name.ends_with(".dll") && is_hook(name))
        && !names.iter().any(|name| name.ends_with(".asi") && !name.contains("menu"))
}

/// What a mod needs comes before it, then loaders and frameworks. Otherwise the user's order stays.
pub fn auto_sort(mods: &IndexMap<String, Mod>, entries: &[Entry]) -> Result<Vec<Entry>> {
    let mut left: Vec<&Entry> = entries.iter().filter(|entry| mods.contains_key(&entry.id)).collect();
    let (known, mut placed, mut sorted): (HashSet<&str>, _, _) = (left.iter().map(|entry| entry.id.as_str()).collect(), HashSet::new(), Vec::new());
    while !left.is_empty() {
        let next = left.iter().enumerate().filter(|(_, entry)| mods[&entry.id].requires.iter().all(|need| need.id == entry.id || !known.contains(need.id.as_str()) || placed.contains(need.id.as_str())))
            .min_by_key(|(at, entry)| (!is_framework(&mods[&entry.id]), *at)).map(|(at, _)| at);
        let Some(at) = next else {
            bail!("Dependency cycle between: {}", left.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>().join(", "));
        };
        let entry = left.remove(at);
        placed.insert(entry.id.as_str());
        sorted.push(entry.clone());
    }
    Ok(sorted)
}
