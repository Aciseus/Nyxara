//! Is a mod really where the game can use it? Looks at the files on the disk, not at what Nyxara meant to do.

use indexmap::IndexMap;
use nyxara_core::error::Result;
use nyxara_manager::config::own_folder;
use nyxara_manager::deployer::{outside, unmarked, Action, HELD, MODS, PROGRAM, VISE};
use nyxara_manager::found::LOADER;
use nyxara_manager::handover::vodka_settings;
use nyxara_manager::library::{is_hook, other_package, sits_beside, PROXY_DLLS};
use nyxara_manager::manager::Manager;
use nyxara_manager::places::{needs_vise, plugin_kind, Plugin};
use nyxara_manager::state::Entry;
use nyxara_manager::trust::needed_dlls;
use nyxara_manager::util::file_hash;
use nyxara_manager::{disk, runners, windows};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const HOOK: &str = "ViceHook.dll";
pub const MENU: &str = "ViceMenu.asi";
/// Loads ViceHook in builds of larp that have no mods folder.
pub const STARTER: &str = "xinput1_4.dll";
pub const HOOK_REPO: &str = "0x000NULL/ViceHook";
pub const VISE_REPO: &str = "letilav0/VISE";

/// How one mod is doing. `fix` names what the button beside it does.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Ready {
    pub level: &'static str,
    pub short: String,
    pub long: String,
    pub fix: &'static str,
}

impl Ready {
    fn warn(short: impl Into<String>, long: impl Into<String>, fix: &'static str) -> Self {
        Self { level: "warn", short: short.into(), long: long.into(), fix }
    }
}

/// Whether the switch Native mods of the VODKA launcher is off. Only read, never changed.
fn vodka_is_off() -> bool {
    vodka_settings().and_then(|data| data.pointer("/launch/disableNativeMods")?.as_bool()).unwrap_or(false)
}

fn names_in(folder: Option<&Path>) -> HashSet<String> {
    folder.and_then(|folder| disk::list(folder).ok()).unwrap_or_default().iter().map(|path| disk::name(path).to_lowercase()).collect()
}

fn left_out(files: &[String]) -> String {
    let more = if files.len() > 3 { format!(" and {} more", files.len() - 3) } else { String::new() };
    let names = files.iter().take(3).map(disk::name).collect::<Vec<_>>().join(", ") + &more;
    format!("{names} would replace {} of the game itself. Nyxara never writes into the game folder, so it left them out. The rest of the mod is in place.", if files.len() == 1 { "a file" } else { "files" })
}

impl Manager {
    /// The first DLL a plugin cannot start without and that this computer does not have. Only Windows can tell.
    fn absent(&self, path: &Path) -> Option<String> {
        if !cfg!(windows) {
            return None;
        }
        let mine = self.settings();
        let places: Vec<PathBuf> = [path.parent().map(Path::to_path_buf), mine.mods(), mine.game(), mine.runner(), Some(windows::system_dir())].into_iter().flatten().collect();
        needed_dlls(path).ok()?.into_iter().find(|name| !name.starts_with("api-ms-") && !name.starts_with("ext-ms-") && !places.iter().any(|place| place.join(name).is_file()))
    }

    /// What is wrong with the loader that these files wait for.
    fn missing_loader(&self, entries: &[&Entry], runner: &str) -> Result<Option<Ready>> {
        let mine = self.settings();
        let is_plugin = |rel: &str| matches!(disk::ending(rel).as_str(), ".asi" | ".dll");
        let in_mods: Vec<&&Entry> = entries.iter().filter(|entry| entry.rel.starts_with(MODS)).collect();
        for entry in &in_mods {
            if needs_vise(unmarked(&entry.rel), Some(&self.place(&entry.rel)?)) {
                return Ok(Some(if mine.runner_dir.is_empty() {
                    Ready::warn("Needs VISE", "This mod is made for VISE, which works beside your launcher. Choose the folder of your launcher first.", "folder")
                } else {
                    Ready::warn("Needs VISE", "This mod is made for VISE, and VISE is not beside your launcher yet.", "vise")
                }));
            }
        }
        if runner == "VODKA" && in_mods.iter().any(|entry| is_plugin(&entry.rel)) && vodka_is_off() {
            return Ok(Some(Ready::warn("Switched off in VODKA", "Native mods are off in the VODKA launcher. Open Mods there and switch Native mods on.", "")));
        }
        let plugins: Vec<&&Entry> = entries.iter().filter(|entry| disk::ending(&entry.rel) == ".asi" && !entry.rel.starts_with(VISE)).collect();
        let scripts = entries.iter().any(|entry| entry.rel.to_lowercase().ends_with("/main.lua"));
        if let Some(mods) = mine.mods() {
            let have = names_in(Some(&mods));
            let has = |name: &str| have.contains(&name.to_lowercase());
            let loose: Vec<PathBuf> = plugins.iter().filter(|entry| entry.rel.starts_with(MODS)).map(|entry| self.place(&entry.rel)).collect::<Result<_>>()?;
            if !loose.is_empty() && !has(HOOK) && (!runners::LOADS_PLUGINS.contains(&runner) || loose.iter().any(|path| plugin_kind(Some(path)) == Plugin::Hook)) {
                return Ok(Some(Ready::warn("Needs ViceHook", "The files are in place, but ViceHook has to load them, and it is not in your mods folder.", "hook")));
            }
            if let Some(larp) = mine.runner().map(|folder| folder.join("larp.exe")).filter(|larp| runner == "larp" && (!loose.is_empty() || scripts) && larp.is_file()) {
                if !runners::loads_mods(&larp)? && !larp.with_file_name(STARTER).is_file() {
                    return Ok(Some(Ready::warn("Needs a starter", "This build of larp does not load mods by itself. A small file from ViceHook beside larp.exe does that.", "starter")));
                }
            }
            if scripts && !(has(HOOK) && has(MENU)) {
                return Ok(Some(Ready::warn("Needs ViceHook", "Lua mods are run by ViceMenu, which comes with ViceHook. It is not in your mods folder.", "hook")));
            }
            if !has(LOADER) && entries.iter().any(|entry| unmarked(&entry.rel).starts_with("rpf/") && entry.rel.starts_with(MODS)) {
                return Ok(Some(Ready::warn("Needs a loader", "Open the RPF Manager and install an archive mod again to add it.", "archives")));
            }
        } else if let Some(game) = mine.game().filter(|_| !plugins.is_empty() || scripts) {
            if !names_in(Some(&game)).iter().any(|name| PROXY_DLLS.contains(&name.as_str()) || name.ends_with(".dll") && is_hook(name)) {
                return Ok(Some(Ready::warn("Needs a loader", "The files are in your game folder, but nothing there loads plugins. If another program runs your game, choose its mods folder in Settings.", "folder")));
            }
        }
        for entry in entries.iter().filter(|entry| is_plugin(&entry.rel) && outside(&entry.rel)) {
            if let Some(name) = self.absent(&self.place(&entry.rel)?) {
                let runtime = ["vcruntime", "msvcp", "concrt", "vcomp"].iter().any(|start| name.starts_with(start));
                let more = if runtime { " It comes with Microsoft's Visual C++ package." } else { "" };
                return Ok(Some(Ready::warn(format!("Needs {name}"), format!("{} cannot start without {name}, which this computer does not have.{more}", disk::name(&entry.rel)), if runtime { "runtime" } else { "" })));
            }
        }
        Ok(None)
    }

    /// What has to be there before plugins can run, for the Game page.
    pub fn loaders(&self) -> Vec<(&'static str, String)> {
        let mine = self.settings();
        if !self.game_ready() {
            return Vec::new();
        }
        let mut rows = vec![("Runner", if mine.runner_exe.is_empty() { "Not chosen yet. Launch needs it".into() } else { format!("{} runs your game", disk::name(&mine.runner_exe)) })];
        if let Some(mods) = mine.mods() {
            let have = names_in(Some(&mods));
            rows.extend([(HOOK, ".asi plugins"), (MENU, "Lua mods"), (LOADER, "archive mods")].iter().filter(|(name, _)| !have.contains(&name.to_lowercase())).map(|(name, what)| (*name, format!("Not there. Needed for {what}"))));
        }
        rows
    }

    /// {mod: how it is doing} for every mod that is on. `full` also compares each file with the original.
    pub fn check_ready(&self, full: bool) -> Result<IndexMap<String, Ready>> {
        let mut result = IndexMap::new();
        if !self.can_place() {
            return Ok(result);
        }
        let (mine, mods, journal, resolution) = (self.settings(), self.mods()?, self.state.journal()?, self.resolve()?);
        let runner = runners::runner_name(mine.mods().as_deref(), mine.runner().as_deref());
        let plan = self.plan(&resolution, &mods)?;
        let held: HashSet<String> = self.state.note(HELD).unwrap_or_default();
        let (mut in_game, mut waits): (HashMap<&str, Vec<String>>, HashMap<&str, String>) = Default::default();
        for item in &plan {
            if item.action == Action::GameFile {
                in_game.entry(&item.id).or_default().push(item.file.clone());
            } else if !item.action.waits() && held.contains(&item.rel.to_lowercase()) {
                waits.entry(&item.id).or_insert_with(|| disk::name(&item.rel));
            }
        }
        let own_mods = mine.mods().is_none_or(|mods| mods == own_folder().join("mods"));
        for id in &resolution.order {
            let (one, entries) = (&mods[id], journal.iter().filter(|entry| entry.mod_id == *id).collect::<Vec<_>>());
            let beside = sits_beside(one);
            let state = if mine.runner_dir.is_empty() && own_mods {
                Ready::warn("Needs your launcher", "Nyxara has not found the program that runs your game (VODKA, VIctory, darner or larp), so nothing loads your mods yet. Choose it in Folders.", "folder")
            } else if beside && mine.runner_dir.is_empty() && !mine.mods_dir.is_empty() {
                Ready::warn("Needs your launcher", "This mod only works beside the program that runs your game, and Nyxara does not know yet where that is.", "runner")
            } else if let Some(other) = other_package(one) {
                let name = other.rsplit('/').next().unwrap_or(other);
                Ready::warn("Not this mod", format!("An earlier Nyxara downloaded {name} instead of this mod, because the mod's page links to it. Remove it and install it again from Browse."), "")
            } else if let Some(name) = waits.get(id.as_str()) {
                Ready::warn("Waits for the game", format!("{name} is in use by the game or another program, so the new one is not in place yet. Close it, then deploy again."), "deploy")
            } else if entries.is_empty() {
                let taken = plan.iter().find(|item| beside && item.id == *id && item.action == Action::Taken).map(|item| item.rel.strip_prefix(PROGRAM).unwrap_or(&item.rel));
                match (taken, in_game.get(id.as_str())) {
                    (Some(name), _) => Ready::warn(format!("{name} is taken"), format!("Another program already has its own {name} beside your launcher, such as an upscaler. Nyxara does not replace it, so this mod is not in the game."), ""),
                    (_, Some(files)) => Ready::warn("Would change the game folder", left_out(files), ""),
                    _ => continue,
                }
            } else {
                let (mut gone, mut wrong) = (None, None);
                for entry in &entries {
                    let path = self.place(&entry.rel)?;
                    if entry.status != "done" || !path.is_file() {
                        gone.get_or_insert_with(|| disk::name(&entry.rel));
                    } else if full && gone.is_none() && wrong.is_none() && file_hash(&path, &entry.hash_algorithm, &self.state)? != entry.sha {
                        wrong = Some(disk::name(&entry.rel));
                    }
                }
                if let Some(name) = gone {
                    Ready { level: "error", ..Ready::warn("Files missing", format!("{name} is no longer where Nyxara put it. Your antivirus may have removed it."), "deploy") }
                } else if let Some(name) = wrong {
                    Ready { level: "error", ..Ready::warn("Files changed", format!("{name} is not the file that Nyxara put there."), "deploy") }
                } else if let Some(missing) = self.missing_loader(&entries, runner)? {
                    missing
                } else if let Some(files) = in_game.get(id.as_str()) {
                    Ready::warn("Partly in game", left_out(files), "")
                } else {
                    Ready { level: "ok", ..Ready::warn("Ready in game", "Every file is in place, and what loads it is there.", "") }
                }
            };
            result.insert(id.clone(), state);
        }
        Ok(result)
    }
}
