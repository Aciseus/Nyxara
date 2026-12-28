//! Lets the program that runs the game find the mods in Nyxara's own folders, %LOCALAPPDATA%/Nyxara/mods, scripts and plugins.
//!
//! - VODKA: its launcher has a setting for one more mods folder, `paths.modsDir` in launcher-config.json. It takes the variable
//!   LARP_MODS_DIR away from what it was started with, so that is of no use there.
//! - larp reads the folder in LARP_MODS_DIR as well as its own. Nyxara sets it when it starts the game.
//! - VISE, VIctory, darner and builds of larp without that variable read only folders beside themselves. They get links to the files
//!   there: the same file under a second name, or a copy where the drive has no links. The changed archives stay where they are, for
//!   nyxara_mods.txt beside the loader says where that is.
//!
//! Whatever cannot be set gets links too, such as VODKA while its launcher is open. A file that is already in such a place is kept under
//! another name and comes back when the link goes.

use indexmap::IndexMap;
use nyxara_core::error::Result;
use nyxara_manager::config::{own_folder, Settings};
use nyxara_manager::deployer::{InUse, ASIDE};
use nyxara_manager::found::LOADER;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{self, env_path, file_hash, norm, read_json, same_path, sha256_file, write_json};
use nyxara_manager::{disk, runners, windows};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Where the state notes the links, {place: fingerprint of the file}, and the folders that had to be made for them.
const LINKS: &str = "links";
const MADE: &str = "link_folders";
/// Ending of a file whose place a link has taken.
const KEPT: &str = ".nyxara-kept";
/// Tells a loader that is a link where the changed archives are.
const POINTER: &str = "nyxara_mods.txt";
const WINDOW: &str = "vodka-launcher.exe";
/// The folders that VISE reads.
const FOR_VISE: [&str; 6] = ["plugins", "scripts", "mods/stream", "mods/common", "mods/platform", "mods/update"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// It is the launcher's own folder, or there is no launcher.
    Nothing,
    Setting,
    Variable,
    Links,
}

// ------------------------------------------------------------ VODKA's setting
fn vodka_file() -> Option<PathBuf> {
    env_path("APPDATA").map(|place| place.join("app.skuza.vodka/launcher-config.json"))
}

/// The settings of VODKA's launcher, if they look as they should.
pub fn vodka_settings() -> Option<Value> {
    read_json::<Value>(vodka_file()?).filter(|data| data.get("paths").is_some_and(Value::is_object))
}

fn vodka_folder() -> Option<String> {
    vodka_settings()?.pointer("/paths/modsDir")?.as_str().map(String::from)
}

/// Write the setting. Not while the launcher is open: it would write its own version over it.
fn set_vodka(folder: &str) -> bool {
    let (Some(file), Some(mut data)) = (vodka_file(), vodka_settings()) else { return false };
    if !windows::running(&[WINDOW]).is_empty() {
        return false;
    }
    data["paths"]["modsDir"] = folder.into();
    write_json(file, &data).is_ok()
}

/// The program that runs the game, if it is there.
pub fn program(mine: &Settings) -> Option<PathBuf> {
    Settings::path(&mine.runner_exe).or_else(|| runners::program_in(Path::new(&mine.runner_dir))).filter(|program| program.is_file())
}

/// Files that mods brought: no old ones, no logs.
fn files(folder: &Path) -> Vec<PathBuf> {
    disk::walk(folder).into_iter().filter(|file| ![ASIDE, KEPT, ".log"].iter().any(|ending| disk::name(file).ends_with(ending))).collect()
}

impl Manager {
    /// How the launcher finds the mods folder.
    pub fn way(&self) -> Way {
        let mine = self.settings();
        let (Some(program), Some(mods)) = (program(&mine), mine.mods()) else { return Way::Nothing };
        if same_path(&mods, runners::folder_for(&program)) {
            return Way::Nothing;
        }
        if disk::name(runners::starter(&program)).eq_ignore_ascii_case(WINDOW) {
            let there = vodka_folder().is_some_and(|now| if now.is_empty() { set_vodka(&mods.to_string_lossy()) } else { same_path(now, &mods) });
            return if there { Way::Setting } else { Way::Links };
        }
        let others = env_path(runners::VARIABLE).is_some_and(|other| !same_path(other, &mods));      // someone's own folder, which has to go on working
        let knows = runners::LOADS_PLUGINS.contains(&runners::title(&program)) && runners::loads_mods(&program).unwrap_or(false);
        if knows && !others { Way::Variable } else { Way::Links }
    }

    /// What the launcher has to be started with.
    pub fn launcher_variables(&self) -> Vec<(&'static str, String)> {
        if self.way() == Way::Variable { vec![(runners::VARIABLE, self.settings().mods_dir.clone())] } else { Vec::new() }
    }

    /// {place: file in Nyxara's folders} of everything in them, also of what somebody has put there by hand.
    fn wanted_links(&self) -> Result<IndexMap<PathBuf, PathBuf>> {
        let (mine, home, mut places) = (self.settings(), own_folder(), IndexMap::new());
        if !mine.vise_dir.is_empty() && !same_path(&mine.vise_dir, &home) {
            for file in FOR_VISE.iter().flat_map(|top| files(&home.join(top))) {
                places.insert(Path::new(&mine.vise_dir).join(disk::below(&file, &home)), file);
            }
        }
        let (Some(program), Some(mods)) = (program(&mine).filter(|_| self.way() == Way::Links), mine.mods()) else { return Ok(places) };
        let beside = runners::folder_for(&program);
        for file in files(&mods) {
            let rel = disk::below(&file, &mods);
            let top = rel.split_once('/').map(|(top, _)| top.to_lowercase());
            // the changed archives and what the engine notes about them stay, and VISE has had its part already
            if !top.is_some_and(|top| ["rpf", "nyxara"].contains(&top.as_str()) || FOR_VISE.contains(&format!("mods/{top}").as_str())) {
                places.insert(beside.join(rel), file);
            }
        }
        if mods.join(LOADER).is_file() {
            let (pointer, text) = (self.paths.root.join(POINTER), mods.to_string_lossy().into_owned());
            if disk::read_text(&pointer).ok().as_ref() != Some(&text) { disk::write(&pointer, text)?; }
            places.insert(beside.join(POINTER), pointer);
        }
        Ok(places)
    }

    fn link(&self, file: &Path, place: &Path) -> Result<()> {
        let new: Vec<String> = place.ancestors().skip(1).take_while(|folder| !folder.is_dir()).map(|folder| folder.to_string_lossy().into()).collect();
        if !new.is_empty() {
            disk::make_parent(place)?;
            let made: Vec<String> = self.state.note(MADE).unwrap_or_default();
            self.state.set_note(MADE, &[made, new].concat())?;
        }
        // a copy on another drive, or on one without links
        std::fs::hard_link(file, place).or_else(|_| disk::copy(file, place))
    }

    /// Remove a link and bring back what was there before.
    fn unlink(&self, place: &Path) -> Result<()> {
        self.take_away(place)?;
        let before = place.with_file_name(format!("{}{KEPT}", disk::name(place)));
        if before.exists() {
            return disk::rename(before, place);
        }
        let mut made: Vec<String> = self.state.note(MADE).unwrap_or_default();
        let (count, mut folder) = (made.len(), place.parent());
        while let Some(at) = folder.filter(|at| disk::is_empty(at)) {
            let Some(known) = made.iter().position(|name| Path::new(name) == at) else { break };
            if std::fs::remove_dir(at).is_err() { break; }          // only those that came with the links; the launcher's own stay
            made.remove(known);
            folder = at.parent();
        }
        if made.len() != count { self.state.set_note(MADE, &made)?; }
        Ok(())
    }

    /// What has to happen to a link that is there. True when it stays.
    fn check_link(&self, place: &Path, file: Option<&PathBuf>, digest: &mut String) -> Result<bool> {
        if place.is_file() {
            if file.is_some_and(|file| windows::same_file(place, file)) {
                return Ok(true);
            }
            if file_hash(place, "sha256", &self.state)? != *digest {     // a mod or its user has changed it there, for example its settings
                let own = file.cloned().unwrap_or_else(|| self.paths.quarantine().join(format!("{}_{}", util::now("%Y%m%d_%H%M%S"), disk::name(place))));
                disk::copy(place, own)?;
                if file.is_some() {
                    *digest = sha256_file(place)?;
                    return Ok(true);
                }
            } else if let Some(file) = file {
                if file_hash(file, "sha256", &self.state)? == *digest { return Ok(true); }       // a copy, and still the same
            }
        }
        self.unlink(place)?;
        Ok(false)
    }

    /// Make the links what they have to be; with `on` false there are none. Returns how many there are.
    pub(crate) fn sync_links(&self, on: bool) -> Result<usize> {
        let wanted = if on { self.wanted_links()? } else { IndexMap::new() };
        let mut noted: IndexMap<String, String> = self.state.note(LINKS).unwrap_or_default();
        let now: HashMap<String, &PathBuf> = wanted.iter().map(|(place, file)| (norm(place), file)).collect();
        let mut waiting = Vec::new();
        let busy = |error: &nyxara_core::error::Error| error.is::<InUse>() || disk::cause(error).is_some();
        for (name, mut digest) in noted.clone() {
            let place = Path::new(&name);
            match self.check_link(place, now.get(&norm(place)).copied(), &mut digest) {
                Ok(true) => { noted.insert(name, digest); }
                Ok(false) => { noted.shift_remove(&name); }
                Err(error) if busy(&error) => waiting.push(disk::name(place)),       // a program has it open: tried again the next time
                Err(error) => return Err(error),
            }
        }
        let there: HashSet<String> = noted.keys().map(norm).collect();
        for (place, file) in wanted.iter().filter(|(place, _)| !there.contains(&norm(place))) {
            let done = (|| {
                if place.exists() {
                    if disk::size(place)? == disk::size(file)? && sha256_file(place)? == sha256_file(file)? {
                        return Ok(None);                 // somebody has put the same file there
                    }
                    disk::rename(place, place.with_file_name(format!("{}{KEPT}", disk::name(place))))?;
                }
                self.link(file, place)?;
                file_hash(file, "sha256", &self.state).map(Some)
            })();
            match done {
                Ok(digest) => noted.extend(digest.map(|digest| (place.to_string_lossy().into_owned(), digest))),
                Err(error) if busy(&error) => waiting.push(disk::name(place)),
                Err(error) => return Err(error),
            }
        }
        self.state.set_note(LINKS, &noted)?;
        if let Some(name) = waiting.first() {
            self.warn(&format!("{name} is in use by the game or another program, so it was left as it is. Deploy again after closing it."));
        }
        Ok(noted.len())
    }

    /// Before another launcher or mods folder is chosen: the old one is left as it was before Nyxara.
    pub(crate) fn leave_launcher(&self) -> Result<()> {
        self.sync_links(false)?;
        if vodka_folder().is_some_and(|now| !now.is_empty() && self.settings().mods().is_some_and(|mods| same_path(now, mods))) {
            set_vodka("");
        }
        Ok(())
    }
}
