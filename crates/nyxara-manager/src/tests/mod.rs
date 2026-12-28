//! Mods, launchers and a game that are made up, and what Nyxara does with them. Every test has a computer of its own: the launchers, the
//! settings and the network of the one it runs on are never seen (`env`, `running`, `net::open`).

mod deciding;
mod deploying;
mod handing_over;
mod installing;
mod keeping;
mod public;
mod watching;

use nyxara_core::error::Result;
use nyxara_manager::disk;
use nyxara_manager::ingestion::Request;
use nyxara_manager::manager::Manager;
use nyxara_manager::records::Mod;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

thread_local! {
    static PLACES: RefCell<HashMap<String, PathBuf>> = RefCell::default();
    static LAUNCHER_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// What `util::env_path` says in a test.
pub fn env(name: &str) -> Option<PathBuf> {
    PLACES.with_borrow(|places| places.get(name).cloned())
}

/// What `windows::running` says in a test.
pub fn running(names: &[&str]) -> BTreeMap<u32, String> {
    names.iter().filter(|name| LAUNCHER_OPEN.get() && **name == "vodka-launcher.exe").map(|name| (1, name.to_string())).collect()
}

pub fn set_env(name: &str, place: Option<&Path>) {
    PLACES.with_borrow_mut(|places| match place {
        Some(place) => places.insert(name.into(), place.into()),
        None => places.remove(name),
    });
}

pub const EXE: &str = "game_scarlett_master.exe";

/// A computer with a game, and Nyxara on it.
pub struct Computer {
    pub mm: Arc<Manager>,           // closed first, or its files could not be deleted
    top: disk::Box,
}

impl Computer {
    /// Without a launcher and a mods folder.
    pub fn bare() -> Self {
        let top = disk::Box::new(&std::env::temp_dir().join("nyxara-tests"), "pc_").unwrap();
        PLACES.with_borrow_mut(HashMap::clear);
        LAUNCHER_OPEN.set(false);
        for name in ["LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE"] {
            fs::create_dir_all(top.join(name)).unwrap();
            set_env(name, Some(&top.join(name)));
        }
        set_env("NYXARA_PROGRAM", Some(&top.join("none.exe")));      // also keeps the list of installed programs out
        let game = top.join("Grand Theft Auto VI");
        for (name, data) in [(EXE, "EXE-build-1"), ("settings.ini", "vanilla-settings"), ("data/common.rpf", "vanilla-rpf"), ("data/extra.rpf", "vanilla-extra")] {
            put(&game.join(name), data);
        }
        let mm = Manager::open(top.join("data")).unwrap();
        Self { mm, top }
    }

    /// With the mods folder of a launcher.
    pub fn new() -> Self {
        let pc = Self::bare();
        fs::create_dir_all(pc.at("launcher")).unwrap();
        pc.mm.set_mods_folder(Some(&pc.mods())).unwrap();
        pc.mm.set_game(&pc.game()).unwrap();
        pc
    }

    pub fn at(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.top.to_path_buf(), |path, part| path.join(part))
    }

    pub fn game(&self) -> PathBuf {
        self.at("Grand Theft Auto VI")
    }

    pub fn mods(&self) -> PathBuf {
        self.at("launcher/mods")
    }

    /// Nyxara's own folder for the mods in use.
    pub fn own(&self) -> PathBuf {
        self.at("LOCALAPPDATA/Nyxara")
    }

    /// Nyxara is closed and opened again.
    pub fn again(&mut self) -> Result<()> {
        self.mm = Manager::open(self.mm.paths.root.clone())?;
        Ok(())
    }

    /// A download. A `mod.json` among the files is its manifest.
    pub fn zip(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.at(&format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    pub fn try_add(&self, name: &str, files: &[(&str, &[u8])]) -> Result<Mod> {
        self.mm.add_mod(Request::new(&self.zip(name, files)))
    }

    /// Install a mod with a manifest that only says its name.
    pub fn add(&self, name: &str, files: &[(&str, &[u8])]) -> String {
        let about = manifest(name, "1.0");
        self.try_add(name, &[&[("mod.json", about.as_bytes())], files].concat()).unwrap().id
    }

    /// Install a mod and switch it on, as the last one.
    pub fn on(&self, name: &str, files: &[(&str, &[u8])]) -> String {
        let id = self.add(name, files);
        self.mm.set_enabled(&id, true).unwrap();
        id
    }

    pub fn deploy(&self) -> Vec<nyxara_manager::deployer::Item> {
        self.mm.deploy(false).unwrap()
    }

    pub fn journal(&self) -> Vec<String> {
        self.mm.state.journal().unwrap().into_iter().map(|entry| entry.rel).collect()
    }

    /// How many changes the next deploy would make.
    pub fn pending(&self) -> usize {
        self.mm.pending_changes(&self.mm.resolve().unwrap(), &self.mm.mods().unwrap()).unwrap().len()
    }

    /// What the page says about a mod in a few words, and what its button does.
    pub fn ready(&self, id: &str) -> nyxara_manager::ready::Ready {
        self.mm.check_ready(true).unwrap()[id].clone()
    }
}

pub fn manifest(name: &str, version: &str) -> String {
    format!(r#"{{"id": "{name}", "name": "{name}", "version": "{version}"}}"#)
}

pub fn put(path: &Path, data: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

pub fn read(path: PathBuf) -> String {
    String::from_utf8_lossy(&fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))).into_owned()
}

/// Every file below a folder with what is in it.
pub fn snapshot(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    disk::walk(folder).into_iter().map(|path| (disk::below(&path, folder), fs::read(&path).unwrap())).collect()
}

pub fn names(folder: &Path) -> Vec<String> {
    snapshot(folder).into_keys().collect()
}

/// The message of something that has to fail.
#[track_caller]
pub fn refused<T>(done: Result<T>, words: &str) -> String {
    let error = done.err().unwrap_or_else(|| panic!("this should have been refused: {words}")).to_string();
    assert!(error.contains(words), "{error:?} does not say {words:?}");
    error
}

pub fn launcher_open(open: bool) {
    LAUNCHER_OPEN.set(open);
}
