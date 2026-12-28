//! The state of everything as the page shows it: one object with the mods, conflicts, profiles and the game.

use indexmap::{IndexMap, IndexSet};
use nyxara_core::error::Result;
use nyxara_manager::app::{several, App};
use nyxara_manager::config::{storefront, Build, VERSION};
use nyxara_manager::library::{category_now, repo_of, source_of, CATEGORIES};
use nyxara_manager::manager::Mods;
use nyxara_manager::merger::can_merge;
use nyxara_manager::profiles::{Entry, Profile};
use nyxara_manager::ready::Ready;
use nyxara_manager::resolver::{Issue, Level, Resolution};
use nyxara_manager::state::Entry as Placed;
use nyxara_manager::util::{human_size, read_json, write_json};
use nyxara_manager::{disk, windows};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const READABLE: [&str; 16] = [".xml", ".meta", ".ini", ".cfg", ".dat", ".txt", ".json", ".toml", ".lua", ".cs", ".js", ".yml", ".yaml", ".csv", ".ide", ".ipl"];
/// What a mod's row says when something is wrong with it.
const PROBLEMS: [(&str, &str); 8] = [
    ("dep-missing", "Needs another mod"), ("dep-disabled", "Needs a mod that is off"), ("dep-version", "Needs a newer mod"), ("dep-order", "Loads too early"),
    ("declared-conflict", "Incompatible"), ("loader-missing", "Loader missing"), ("loader-unknown", "Needs a loader"), ("script-held", "Held back after a game update"),
];

/// A file that several mods bring.
struct Clash {
    key: String,
    rel: String,
    mods: Vec<String>,
    /// open: the user can choose. order: the later mod wins. same: no difference. merged: put together.
    state: &'static str,
}

/// Everything a row of the list is made from.
struct Seen<'a> {
    mods: &'a Mods,
    place: HashMap<&'a str, usize>,
    issues: &'a [(&'a Issue, String)],
    checks: &'a IndexMap<String, Ready>,
    clashes: HashMap<(&'a str, &'a str), &'a Clash>,
    wins: HashMap<&'a str, &'a str>,
    loses: HashMap<&'a str, Vec<&'a str>>,
    inside: &'a HashSet<&'a str>,
    build: &'a Build,
}

impl App {
    /// Notes about profiles that are no part of them: when each was played, and its picture.
    pub(super) fn profile_notes(&self) -> Map<String, Value> {
        read_json(self.manager.paths.root.join("profiles_seen.json")).unwrap_or_default()
    }

    pub(super) fn change_notes(&self, how: impl FnOnce(&mut Map<String, Value>)) -> Result<()> {
        let _only = self.notes.lock();
        let mut notes = self.profile_notes();
        how(&mut notes);
        write_json(self.manager.paths.root.join("profiles_seen.json"), &notes)
    }

    pub(super) fn note_profile(&self, name: &str, key: &str, value: Value) -> Result<()> {
        self.change_notes(|notes| {
            let about = notes.entry(name).or_insert_with(|| json!({}));
            if !about.is_object() { *about = json!({}); }
            about[key] = value;
        })
    }

    /// Mods that were uninstalled, but whose files are still there.
    pub(super) fn trash(&self, mods: &Mods) -> IndexSet<String> {
        self.manager.state.note::<IndexSet<String>>("trash").unwrap_or_default().into_iter().filter(|id| mods.contains_key(id)).collect()
    }

    fn profile_rows(&self, mods: &Mods) -> Vec<Value> {
        let (notes, faces) = (self.profile_notes(), self.faces());
        let mut rows: Vec<Value> = self.manager.profiles.names().into_iter().enumerate().filter_map(|(number, name)| {
            let profile = self.manager.profiles.load_with(&name, mods).map_err(|error| self.manager.warn(&format!("Profile {name} could not be read: {error}"))).ok()?;
            let about = notes.get(&name).cloned().unwrap_or_default();
            let picture = about["picture"].as_str().filter(|picture| !picture.is_empty() && faces.join(picture).is_file());
            Some(json!({
                "n": name, "on": profile.mods.iter().filter(|entry| entry.enabled).count(), "all": profile.mods.len(), "last": about["last"].as_f64().unwrap_or(0.0),
                "a": (["artD", "artF", "artE"][number % 3]), "img": picture.map(|picture| format!("face/{picture}")).unwrap_or_default(),
            }))
        }).collect();
        rows.sort_by_key(|row| row["n"] != "default");
        rows
    }

    pub fn state(&self) -> Result<Value> {
        let mm = &self.manager;
        let _only = mm.alone();
        let (mine, everything, profile) = (mm.settings(), mm.mods()?, mm.active_profile()?);
        let hidden = self.trash(&everything);
        let mods: Mods = everything.iter().filter(|(id, _)| !hidden.contains(*id)).map(|(id, one)| (id.clone(), one.clone())).collect();
        let entries: Vec<&Entry> = profile.mods.iter().filter(|entry| mods.contains_key(&entry.id)).collect();
        let (resolution, there, able) = (mm.resolve_in(&mine.active_profile, &everything)?, mm.game_ready(), mm.can_place());
        let checks = if able { mm.check_ready(false)? } else { IndexMap::new() };
        let journal = mm.state.journal()?;
        let pending = self.pending_rows(&resolution, &everything, &journal, able);
        let build = mm.build();
        let clashes = clashes(&resolution, &everything, &profile);
        let issues: Vec<(&Issue, String)> = resolution.issues.iter().filter(|issue| matches!(issue.level, Level::Error | Level::Warn) && issue.code != "file-conflict")
            .map(|issue| (issue, sentence(issue, &everything))).collect();
        let (mut wins, mut loses) = (HashMap::new(), HashMap::<&str, Vec<&str>>::new());
        for clash in clashes.iter().filter(|clash| clash.state != "merged") {
            let [before @ .., last] = &clash.mods[..] else { continue };
            if let Some(over) = before.last() { wins.entry(last.as_str()).or_insert(over.as_str()); }
            for one in before { loses.entry(one).or_default().push(last); }
        }
        let inside = journal.iter().map(|entry| entry.mod_id.as_str()).collect();
        let seen = Seen {
            mods: &everything, place: entries.iter().enumerate().map(|(at, entry)| (entry.id.as_str(), at + 1)).collect(), issues: &issues, checks: &checks,
            clashes: clashes.iter().flat_map(|clash| clash.mods.iter().map(move |id| ((clash.key.as_str(), id.as_str()), clash))).collect(), wins, loses, inside: &inside, build: &build,
        };
        let rows: Vec<Value> = entries.iter().map(|entry| self.row(entry, &seen)).collect();
        let known = |key: &str| mm.state.note_value(key).as_f64().unwrap_or(0.0);
        let updates: Map<String, Value> = self.mod_updates.lock().iter().filter(|(_, one)| one.update && !one.pinned).map(|(id, one)| (id.clone(), one.latest.clone().into())).collect();
        let session = self.session.lock().clone();
        let backups: Vec<Value> = mm.vault().entries().into_iter().map(|one| {
            let version = if one.version.is_empty() { "unknown" } else { &one.version };
            json!({"id": one.hash, "t": one.saved, "x": format!("Game version {version}, {}", human_size(one.size as f64)), "now": one.hash == build.hash})
        }).collect();
        Ok(json!({
            "ver": format!("v{VERSION}"), "profile": mine.active_profile, "profiles": self.profile_rows(&mods), "mods": rows, "pending": pending,
            "conflicts": clashes.iter().map(|clash| json!({
                "key": clash.key, "rel": clash.rel, "n": disk::name(&clash.rel), "mods": clash.mods, "state": clash.state, "names": clash.mods.iter().map(|id| &everything[id].name).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "issues": issues.iter().map(|(issue, text)| json!({"mod": issue.id, "level": issue.level.name(), "code": issue.code, "x": text})).collect::<Vec<_>>(),
            "cats": CATEGORIES, "options": self.options(), "undo": mm.can_undo_deploy(), "bisect": self.hunt_row(&everything), "hand": self.hand.lock().len(), "updates": updates,
            "newer": self.release.lock().as_ref().map(|one| one.version.clone()).unwrap_or_default(), "jobs": self.job_rows(), "have": self.have(&mods), "heroes": self.heroes,
            "game": {
                "dir": mine.game_dir, "ready": there, "able": able, "version": if there { mm.game_version() } else { String::new() }, "exe": build.version,
                "store": if there { storefront(&mine.game_dir) } else { "" }, "baseline": !mine.build_hash.is_empty(),
                "changed": !mine.build_hash.is_empty() && !build.hash.is_empty() && build.hash != mine.build_hash, "running": session.is_some(),
                "starting": self.starting.load(std::sync::atomic::Ordering::Relaxed), "clean": session.is_some_and(|session| session.clean),
                "mods": mine.mods_dir, "runner": if mine.runner_exe.is_empty() { &mine.runner_dir } else { &mine.runner_exe }, "name": self.runner(),
                "checked": known("checked"), "broken": known("broken") as u64, "free": self.free_space(), "saves": mine.saves_dir, "downloads": self.downloads_folder(),
                "library": mm.paths.staging(), "backups": backups,
            },
        }))
    }

    fn free_space(&self) -> u64 {
        let mine = self.manager.settings();
        let place = mine.mods().or_else(|| mine.game()).unwrap_or_else(|| self.manager.paths.root.clone());
        place.ancestors().find(|place| place.exists()).map_or(0, windows::free_space)
    }

    /// What a deploy would change, one line for each mod.
    pub(super) fn pending_rows(&self, resolution: &Resolution, mods: &Mods, journal: &[Placed], able: bool) -> Vec<Value> {
        let before: HashSet<&str> = journal.iter().map(|entry| entry.mod_id.as_str()).collect();
        if !able {
            return resolution.order.iter().filter(|id| !before.contains(id.as_str())).map(|id| json!({"n": mods[id].name, "w": "New"})).collect();
        }
        let changes = self.manager.pending_changes(resolution, mods).unwrap_or_else(|error| {
            self.manager.warn(&error.to_string());
            Vec::new()
        });
        let files = changes.iter().fold(IndexMap::<&str, usize>::new(), |mut all, change| { *all.entry(&change.id).or_default() += 1; all });
        files.into_iter().map(|(id, count)| {
            let word = if !before.contains(id) { "New" } else if resolution.order.iter().all(|one| one != id) { "Removed" } else { "Changed" };
            json!({"n": mods.get(id).map_or(id, |one| &one.name), "w": format!("{word}, {}", several(count, "file"))})
        }).collect()
    }

    fn row(&self, entry: &Entry, seen: &Seen) -> Value {
        let (id, on, one) = (entry.id.as_str(), entry.enabled, &seen.mods[&entry.id]);
        let mine = seen.issues.iter().find(|(issue, _)| issue.id == id);
        let waits = seen.checks.get(id).filter(|check| check.level != "ok" && mine.is_none());
        let place = |id: &str| seen.place.get(id).copied().unwrap_or(0);
        let (flag, text) = if let Some((issue, _)) = mine {
            ("odd", PROBLEMS.iter().find(|(code, _)| *code == issue.code).map_or("Needs attention", |(_, text)| text).to_string())
        } else if let Some(check) = waits {
            ("wait", check.short.clone())
        } else if let Some(over) = seen.loses.get(id) {
            ("loses", format!("{} replaced by {}", several(over.len(), "file"), place(over[0])))
        } else if let Some(over) = seen.wins.get(id) {
            ("wins", format!("Wins over {}", place(over)))
        } else {
            ("", if on { "On" } else { "Off" }.to_string())
        };
        let files: Vec<Value> = one.files.iter().map(|(rel, file)| {
            let clash = seen.clashes.get(&(rel.to_lowercase().as_str(), id)).copied();
            let (note, hot) = match clash {
                Some(clash) if clash.state == "merged" => ("Combined copy in use".to_string(), false),
                Some(clash) if clash.state != "same" => {
                    let last = &clash.mods[clash.mods.len() - 1];
                    let (word, other) = if last == id { ("Replaces", &clash.mods[clash.mods.len() - 2]) } else { ("Replaced by", last) };
                    (format!("{word} {}", seen.mods[other].name), true)
                }
                _ => (if file.user_edited { "Edited by you".into() } else { human_size(file.size as f64) }, false),
            };
            json!({"n": rel, "x": note, "flag": hot})
        }).collect();
        let cover = one.thumbnail.as_deref().filter(|name| !name.is_empty() && self.manager.paths.staging().join(id).join("docs").join(name).is_file());
        let mark: String = format!("{}{}", one.added, cover.unwrap_or("")).chars().filter(|letter| matches!(letter, '0'..='9' | 'a'..='f')).collect();
        let (url, repo) = (one.origin("url"), repo_of(one));
        let page = if !url.is_empty() { url.to_string() } else if !repo.is_empty() { format!("https://github.com/{repo}") } else { String::new() };
        json!({
            "id": id, "n": one.name, "v": if one.version == "0" { "" } else { &one.version }, "by": one.author, "d": one.description, "k": category_now(&one.category),
            "z": human_size(one.files.values().map(|file| file.size).sum::<u64>() as f64), "o": place(id), "on": on,
            "art": cover.map(|_| format!("cover/{id}?{mark}")).unwrap_or_default(), "when": one.added, "files": files, "flag": flag, "st": text,
            "why": mine.map(|(_, text)| text.as_str()).or(waits.map(|check| check.long.as_str())).unwrap_or(""), "code": mine.map_or("", |(issue, _)| issue.code),
            "fix": waits.map_or("", |check| check.fix), "in": seen.inside.contains(id), "page": page,
            "good": !seen.build.hash.is_empty() && one.compatible_builds.contains(&seen.build.hash), "src": source_of(one), "pinned": one.pinned, "hand": one.adopted.unwrap_or(false),
            "back": self.manager.can_go_back(one), "config": one.files.iter().filter(|(_, file)| file.kind == "config").map(|(rel, _)| rel).collect::<Vec<_>>(),
            "need": one.requires.iter().map(|need| &need.id).collect::<Vec<_>>(),
        })
    }

    fn hunt_row(&self, mods: &Mods) -> Value {
        self.manager.hunt().map_or(Value::Null, |hunt| json!({
            "testing": hunt.testing.iter().filter_map(|id| mods.get(id)).map(|one| &one.name).collect::<Vec<_>>(), "left": hunt.suspects.len(),
        }))
    }
}

/// The message with the names of mods in place of their ids.
pub(super) fn sentence(issue: &Issue, mods: &Mods) -> String {
    let text = pattern!(r"'([^']+)'").replace_all(&issue.message, |found: &regex::Captures| mods.get(&found[1]).map_or(found[1].to_string(), |one| one.name.clone())).into_owned();
    let mut letters = text.chars();
    let start = letters.next().map(|letter| letter.to_uppercase().to_string()).unwrap_or_default();
    format!("{start}{}{}", letters.as_str(), if text.ends_with('.') { "" } else { "." })
}

fn clashes(resolution: &Resolution, mods: &Mods, profile: &Profile) -> Vec<Clash> {
    let mut found: Vec<Clash> = resolution.conflicts.iter().map(|(key, ids)| {
        let mut prints: Vec<&str> = ids.iter().filter_map(|id| mods[id].file_like(key).map(|rel| mods[id].files[rel].sha.as_str())).collect();
        prints.sort();
        let state = if profile.merges.contains(key) || profile.picks.get(key).is_some_and(|saved| saved.sha == prints) {
            "merged"
        } else if prints.iter().all(|one| *one == prints[0]) {
            "same"
        } else if READABLE.contains(&disk::ending(key).as_str()) && (ids.len() == 2 || can_merge(key)) {
            "open"
        } else {
            "order"
        };
        let rel = ids.last().and_then(|id| mods[id].file_like(key)).unwrap_or(key);
        Clash { key: key.clone(), rel: rel.into(), mods: ids.clone(), state }
    }).collect();
    found.sort_by_cached_key(|clash| (clash.state != "open", disk::name(&clash.rel).to_lowercase()));
    found
}
