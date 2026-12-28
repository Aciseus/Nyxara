//! Saving much of the game at once, and models with more to them: everything of one sort, weapons with chosen parts, people and
//! animals with a movement, all that a map file places. And looking for more names.

use super::files::MODELS;
use super::saving::saved;
use super::App;
use crate::archives::free;
use crate::args;
use crate::disk;
use crate::downloads::Cancelled;
use crate::engine::{rows, Watch};
use crate::util::{safe_name, thousands};
use anyhow::{bail, Result};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the engine can collect: its word for it, and the name of the folder that it goes in.
const SORTS: [(&str, &str); 10] = [
    ("films", "Films"), ("data", "Game data"), ("tables", "Tables"), ("textures", "Texture list"), ("heights", "Height maps"), ("paths", "Walking maps"),
    ("handling", "Handling"), ("vehicles", "Vehicles"), ("weapons", "Weapons"), ("wardrobe", "Wardrobe"),
];

/// Things of a map file that go into one model at most.
const MOST_THINGS: usize = 5000;

#[derive(Default)]
pub(super) struct Collecting {
    busy: AtomicBool,
    stop: AtomicBool,
}

/// A slot of a weapon and the part that should be there; none to leave it empty.
#[derive(Clone, Debug, Default, Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Fitted {
    slot: String,
    model: Option<String>,
}

fn is_word(text: &str) -> bool {
    (1..=120).contains(&text.len()) && text.bytes().all(|letter| letter.is_ascii_alphanumeric() || letter == b'_')
}

/// The parts in an address: `barrel=w_x_barrel_02,stock=` has one part and an empty slot.
pub(super) fn fitted(text: &str) -> Result<Vec<Fitted>> {
    text.split(',').filter(|one| !one.is_empty()).map(|one| match one.split_once('=') {
        Some((slot, model)) if is_word(slot) && (model.is_empty() || is_word(model)) => Ok(Fitted { slot: slot.into(), model: Some(model).filter(|model| !model.is_empty()).map(Into::into) }),
        _ => bail!("That is not a part of a weapon."),
    }).collect()
}

/// Marks the one long task as over, however it ends.
struct Over<'a>(&'a Collecting);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

impl App {
    /// Runs a long task of the engine and tells the page how far it is. Only one runs at a time.
    fn collect(&self, title: &str, arguments: Vec<std::ffi::OsString>) -> Result<Option<Vec<u8>>> {
        if self.collecting.busy.swap(true, Ordering::AcqRel) {
            bail!("Nyxara is still busy with the last one.");
        }
        let _over = Over(&self.collecting);
        self.collecting.stop.store(false, Ordering::Relaxed);
        let last = Mutex::new(None::<Instant>);
        self.tell("collecting", json!({"t": title, "p": 0}));
        let hears = |line: &str| if let Some(found) = pattern!(r"^progress (\d+) (\d+)$").captures(line) {
            let [done, whole] = [1, 2].map(|at| found[at].parse::<u64>().unwrap_or(0));
            let mut last = last.lock();
            if last.is_none_or(|then| then.elapsed() > Duration::from_millis(150)) {
                *last = Some(Instant::now());
                self.tell("collecting", json!({"t": title, "p": (done as f64 * 1000.0 / whole.max(1) as f64).round() / 10.0}));
            }
        };
        let stopped = || self.collecting.stop.load(Ordering::Relaxed) || self.is_closing();
        match self.manager.run_engine(arguments, Watch { on_line: Some(&hears), stopped: Some(&stopped), limit: 0 }) {
            Err(error) if error.is::<Cancelled>() || stopped() => Ok(None),
            done => done.map(Some),
        }
    }

    /// Everything of one sort in a new folder where the user wants it. What was saved until then stays if it is stopped.
    pub fn tool_collect(self: &Arc<Self>, what: String) -> Result<Value> {
        let Some((what, called)) = SORTS.into_iter().find(|sort| sort.0 == what) else { bail!("There is no list called {what}.") };
        self.manager.game_folder()?;
        let Some(folder) = self.host.folder("Where should the files go?") else { return Ok(Value::Null) };
        let home = free(folder.join(called));
        disk::make_dir(&home)?;
        let made = self.collect("Saving the files", args!["collect", what, ".", "-o", &home, "--json"]);
        let found = match &made { Ok(Some(output)) => rows(output).len(), _ => 0 };
        // nothing was found, or it was stopped at once
        let empty = std::fs::read_dir(&home).is_ok_and(|mut files| files.next().is_none()) && std::fs::remove_dir(&home).is_ok();
        let stopped = made?.is_none();
        Ok(json!({"path": (!empty).then_some(&home), "folder": home, "n": found, "stopped": stopped}))
    }

    pub fn tool_collect_stop(self: &Arc<Self>) -> Result<()> {
        self.collecting.stop.store(true, Ordering::Relaxed);
        Ok(())
    }

    // ------------------------------------------------------------ names
    /// How many names of fields, sounds and parameters are known.
    pub fn tool_words(self: &Arc<Self>) -> Result<Value> {
        let file = self.manager.archives.names.with_file_name("words.txt");
        let known = std::fs::read_to_string(&file).map(|text| text.lines().filter(|line| line.contains('\t')).count()).unwrap_or(0);
        Ok(json!({"n": known}))
    }

    /// Looks for more of them in the game, and if wanted in a list that the user has.
    pub fn tool_words_find(self: &Arc<Self>, with_list: Option<bool>) -> Result<Value> {
        let mut arguments = args!["names", "words", "."];
        if with_list.unwrap_or(false) {
            let Some(list) = self.host.files("Choose a list of names", &[("Lists", &["txt", "csv", "tsv", "json", "ini"])], false).pop() else { return Ok(Value::Null) };
            arguments.extend(args!["--add", list]);
        }
        let before = self.tool_words()?["n"].as_u64().unwrap_or(0);
        let stopped = self.collect("Looking for names in your game", arguments)?.is_none();
        self.manager.rest_engine();                      // the helper still has the old ones
        let now = self.tool_words()?["n"].as_u64().unwrap_or(0);
        Ok(json!({"n": now, "new": now.saturating_sub(before), "stopped": stopped}))
    }

    // ------------------------------------------------------------ weapons
    /// What can be in each slot of a weapon. The presets come with `read`, for which the game's data is looked through once.
    pub fn rpf_weapon(self: &Arc<Self>, path: String, read: Option<bool>) -> Result<Value> {
        self.manager.ask_json("weapon_parts", json!({"path": self.model(&path)?, "read": read.unwrap_or(false)}))
    }

    /// A weapon with the parts that the user has chosen.
    pub fn rpf_save_weapon(self: &Arc<Self>, path: String, worn: Option<f64>, parts: Vec<Fitted>, only: Option<bool>) -> Result<Value> {
        let place = self.model(&path)?;
        let name = place.rsplit('/').next().unwrap_or(&place).to_string();
        let question = json!({"path": place, "worn": worn.unwrap_or(0.0).clamp(0.0, 100.0), "parts": parts, "only": only.unwrap_or(false), "full": true});
        self.save_model(name.rsplit_once('.').map_or(&name, |(stem, _)| stem), "glb", question)
    }

    fn save_model(&self, name: &str, what: &str, question: Value) -> Result<Value> {
        let Some(folder) = self.host.folder("Where should the copy go?") else { return Ok(Value::Null) };
        let made = self.manager.ask_engine(what, question)?;
        let target = free(folder.join(safe_name(name) + ".glb"));
        disk::write(&target, made)?;
        Ok(saved(&[target], &folder))
    }

    // ------------------------------------------------------------ people, animals and what moves them
    /// What stands on the stage: `kind` is `person` (`id` a character, `look` the outfit), `garment` (`look` the colour) or `model` (`id` its
    /// path). `clip` is the path of a clip dictionary and the clip's name.
    pub fn stage_save(self: &Arc<Self>, kind: String, id: String, look: Option<u64>, clip: Option<Vec<String>>) -> Result<Value> {
        let moves = match clip.as_deref() {
            None | Some([]) => json!([]),
            Some([path, name]) if pattern!(r"\.[a-z]cd$").is_match(path) => json!([[path, name]]),
            _ => bail!("This is not a clip."),
        };
        let look = look.unwrap_or(0);
        let (what, mut question) = match kind.as_str() {
            "person" => ("person", json!({"name": id, "outfit": look})),
            "garment" => ("garment", json!({"name": crate::stage::garment_name(&id)?, "colour": look})),
            "model" => ("glb", json!({"path": self.model(&id)?})),
            _ => bail!("There is nothing here."),
        };
        (question["full"], question["moves"]) = (true.into(), moves);
        let own = id.rsplit('/').next().unwrap_or(&id);
        let own = own.rsplit_once('.').map_or(own, |(stem, _)| stem);
        let name = clip.as_ref().and_then(|clip| clip.get(1)).map_or(own.to_string(), |clip| format!("{own}_{clip}"));
        self.save_model(&name, what, question)
    }

    // ------------------------------------------------------------ maps
    /// All that a map file places, or some of it, as one model.
    pub fn tool_map_export(self: &Arc<Self>, path: String, only: Option<Vec<usize>>) -> Result<Value> {
        let things = self.tool_things(path.clone())?;
        let only: HashSet<usize> = only.unwrap_or_default().into_iter().collect();
        let things: Vec<&Value> = things.as_array().into_iter().flatten().enumerate().filter(|(at, thing)| thing[7] == true && (only.is_empty() || only.contains(at))).map(|(_, thing)| thing).collect();
        if things.is_empty() {
            bail!("This map file places nothing that can be saved.");
        }
        if things.len() > MOST_THINGS {
            bail!("This map file places {} things. {} is the most that fits into one model.", thousands(things.len() as u64), thousands(MOST_THINGS as u64));
        }
        let hashes: Vec<String> = things.iter().filter_map(|thing| thing[1].as_str().map(str::to_string)).collect::<HashSet<_>>().into_iter().collect();
        let models: HashMap<String, String> = self.manager.models_of(&hashes, &MODELS)?;
        let items: Vec<Value> = things.iter().filter_map(|thing| {
            let hash = thing[1].as_str()?;
            Some(json!({"path": models.get(hash)?, "name": thing[2].as_str().unwrap_or(hash), "place": thing[3], "turn": thing[4], "scale": thing[5]}))
        }).collect();
        if items.is_empty() {
            bail!("None of the models that this map file places is known. Read your game first.");
        }
        let (all, found) = (things.len(), items.len());
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        let mut saved = self.save_model(name.rsplit_once('.').map_or(&name, |(stem, _)| stem), "scene", json!({"items": items}))?;
        if !saved.is_null() { (saved["things"], saved["missing"]) = (found.into(), (all - found).into()); }
        Ok(saved)
    }
}

/// The folder for the words that Nyxara found, and when: a game that was updated has new ones.
pub(super) fn words_outdated(names: &PathBuf, version: &str) -> bool {
    let words = names.with_file_name("words.txt");
    !words.is_file() || std::fs::read_to_string(names.with_file_name("words.version")).map_or(true, |known| known.trim() != version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_in_an_address() {
        let parts = fitted("barrel=w_x_01_barrel_02,stock=").unwrap();
        assert_eq!((parts.len(), parts[0].model.as_deref(), &parts[1].slot[..], &parts[1].model), (2, Some("w_x_01_barrel_02"), "stock", &None));
        assert!(fitted("").unwrap().is_empty());
        for wrong in ["barrel", "a/b=c", "a=../x", "=x"] { assert!(fitted(wrong).is_err(), "{wrong}"); }
    }

    #[test]
    fn words_are_looked_for_once_for_each_version() {
        let folder = crate::disk::Box::new(&std::env::temp_dir(), "nyxara-words").unwrap();
        let names = folder.join("names.txt");
        assert!(words_outdated(&names, "1.0"));
        disk::write(&folder.join("words.txt"), b"File\tany\tx\n").unwrap();
        assert!(words_outdated(&names, "1.0"));
        disk::write(&folder.join("words.version"), b"1.0\n").unwrap();
        assert!(!words_outdated(&names, "1.0") && words_outdated(&names, "1.1"));
    }
}
