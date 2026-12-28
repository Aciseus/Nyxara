//! The list of mods: what is on, in which order, what was uninstalled, and files that Nyxara did not put there.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{shown::sentence, App, ANY_FILE};
use nyxara_manager::found::State;
use nyxara_manager::library::{repo_of, CATEGORIES};
use nyxara_manager::manager::Mods;
use nyxara_manager::merger::can_merge;
use nyxara_manager::records::Mod;
use nyxara_manager::{disk, mirror};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How the mods folder looked, so that a change is noticed.
pub(super) type Mark = (Option<PathBuf>, Vec<(PathBuf, u64, i64)>);

/// A mod in the list as the page has it.
#[derive(Clone, Debug, Deserialize)]
pub struct Switch {
    pub id: String,
    #[serde(default)]
    pub on: bool,
}

impl App {
    /// The whole list: which mods are on, and in which order.
    pub fn set_mods(self: &Arc<Self>, entries: Vec<Switch>) -> Result<()> {
        {
            let _only = self.manager.alone();
            let hidden = self.trash(&self.manager.mods()?);
            self.manager.edit_profile(|profile| {
                for entry in profile.mods.iter_mut().filter(|entry| !hidden.contains(&entry.id)) {
                    if let Some(wanted) = entries.iter().find(|wanted| wanted.id == entry.id) { entry.enabled = wanted.on; }
                }
                profile.reorder(&entries.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>());
            })?;
        }
        self.push();
        Ok(())
    }

    pub fn sort_mods(self: &Arc<Self>) -> Result<usize> {
        let moved = {
            let _only = self.manager.alone();
            let order = || -> Result<Vec<String>> { Ok(self.manager.active_profile()?.mods.into_iter().map(|entry| entry.id).collect()) };
            let before = order()?;
            self.manager.auto_sort()?;
            before.iter().zip(order()?).filter(|(one, two)| *one != two).count()
        };
        self.push();
        Ok(moved)
    }

    /// Off and out of the list. The files go at the next deploy or start, so this can be undone until then.
    pub fn remove_mods(self: &Arc<Self>, ids: Vec<String>) -> Result<()> {
        {
            let _only = self.manager.alone();
            self.manager.edit_profile(|profile| ids.iter().for_each(|id| profile.set_enabled(id, false)))?;
            let mut trash = self.trash(&self.manager.mods()?);
            trash.extend(ids);
            self.manager.state.set_note("trash", &trash)?;
        }
        self.push();
        Ok(())
    }

    pub fn restore_mods(self: &Arc<Self>, entries: Vec<Switch>) -> Result<()> {
        {
            let _only = self.manager.alone();
            let mut trash = self.trash(&self.manager.mods()?);
            trash.retain(|id| !entries.iter().any(|entry| entry.id == *id));
            self.manager.state.set_note("trash", &trash)?;
        }
        self.set_mods(entries)
    }

    pub(super) fn out_of_trash(&self, id: &str) -> Result<()> {
        let mut trash = self.trash(&self.manager.mods()?);
        if trash.shift_remove(id) { self.manager.state.set_note("trash", &trash)?; }
        Ok(())
    }

    /// Delete what was uninstalled, as far as it is out of the game.
    pub(super) fn empty_trash(&self) -> Result<()> {
        let inside: HashSet<String> = self.manager.state.journal()?.into_iter().map(|entry| entry.mod_id).collect();
        let mut trash = self.trash(&self.manager.mods()?);
        trash.retain(|id| {
            if inside.contains(id) { return true; }
            if let Err(error) = self.manager.remove_mod(id) { self.manager.warn(&format!("{id} could not be deleted: {error}")); }
            false
        });
        self.manager.state.set_note("trash", &trash)
    }

    // ------------------------------------------------------------ one mod
    pub fn mark_good(self: &Arc<Self>, mid: String, on: bool) -> Result<()> {
        {
            let _only = self.manager.alone();
            if on {
                self.manager.mark_compatible(&mid)?;
            } else {
                let now = self.manager.build().hash;
                self.manager.edit_mod(&mid, |one| one.compatible_builds.retain(|build| *build != now))?;
            }
        }
        self.push();
        Ok(())
    }

    pub fn set_category(self: &Arc<Self>, mid: String, category: String) -> Result<()> {
        if !CATEGORIES.contains(&category.as_str()) {
            bail!("There is no category called {category}");
        }
        {
            let _only = self.manager.alone();
            self.manager.set_category(&mid, &category)?;
        }
        self.push();
        Ok(())
    }

    pub fn pin_mod(self: &Arc<Self>, mid: String, on: bool) -> Result<()> {
        {
            let _only = self.manager.alone();
            self.manager.edit_mod(&mid, |one| one.pinned = on)?;
            if let Some(update) = self.mod_updates.lock().get_mut(&mid) { update.pinned = on; }
        }
        self.push();
        Ok(())
    }

    pub fn go_back(self: &Arc<Self>, mid: String) -> Result<String> {
        {
            let _only = self.manager.alone();
            self.manager.go_back(&mid)?;
        }
        self.push();
        Ok(self.manager.get_mod(&mid)?.version)
    }

    pub fn open_mod(self: &Arc<Self>, mid: String) -> Result<()> {
        self.manager.state.get_mod(&mid)?.ok_or_else(|| anyhow!("This mod isn't installed any more."))?;
        self.host.open(&self.manager.paths.files(&mid).to_string_lossy())
    }

    pub fn open_page(self: &Arc<Self>, mid: String) -> Result<()> {
        let one = self.manager.state.get_mod(&mid)?.unwrap_or_default();
        let (url, repo) = (one.origin("url"), repo_of(&one));
        self.open_link(if url.is_empty() && !repo.is_empty() { format!("https://github.com/{repo}") } else { url.into() })
    }

    pub fn edit_config(self: &Arc<Self>, mid: String, rel: String) -> Result<()> {
        let path = {
            let _only = self.manager.alone();
            self.manager.begin_config_edit(&mid, &rel)?
        };
        self.host.open(&path.to_string_lossy())
    }

    pub fn sync_edits(self: &Arc<Self>) -> Result<Vec<String>> {
        let changed = {
            let _only = self.manager.alone();
            self.manager.sync_config_edits()?
        };
        if !changed.is_empty() { self.push(); }
        Ok(changed)
    }

    pub fn share_mod(self: &Arc<Self>, mid: String) -> Result<String> {
        let one = self.manager.get_mod(&mid)?;
        let Some(target) = self.host.save("Save this mod as a zip", &format!("{mid}-{}.zip", one.version), &[("Zip files", &["zip"])]) else { return Ok(String::new()) };
        self.manager.export_mod(&mid, &target)?;
        Ok(disk::name(target))
    }

    pub fn make_mod(self: &Arc<Self>, name: String, with_files: bool) -> Result<String> {
        let files = if with_files { self.host.files("Choose the files of your mod", ANY_FILE, true) } else { Vec::new() };
        if with_files && files.is_empty() {
            return Ok(String::new());
        }
        let one = {
            let _only = self.manager.alone();
            self.manager.create_mod(&name, &files, "", "")?
        };
        let id = one.id.clone();
        self.installed(one, None)?;
        Ok(id)
    }

    // ------------------------------------------------------------ the mods folder, and files that Nyxara did not put there
    pub(super) fn look_by_hand(&self) {
        let found = if self.manager.game_ready() { self.manager.scan_found() } else { Ok(Vec::new()) };
        *self.hand.lock() = found.unwrap_or_else(|error| {
            self.manager.warn(&format!("The game folder could not be looked through: {error}"));
            Vec::new()
        }).into_iter().filter(|item| item.state != State::Helper).collect();
    }

    /// The list shows what is in the mods folder. Says so when that changed.
    pub(super) fn mirror(self: &Arc<Self>, quiet: bool) {
        *self.folder_mark.lock() = Some(self.mods_mark());
        let result = {
            let _only = self.manager.alone();
            self.manager.sync_mods_folder()
        };
        let result = match result {
            Ok(result) => result,
            Err(error) => return self.manager.warn(&format!("The mods folder could not be read: {error}")),
        };
        if result.changed {
            self.beside(|app| { app.match_mods(); Ok(()) });
        }
        for (names, text) in [(&result.new, "Added to your list"), (&result.gone, "No longer in your mods folder")] {
            if let Some(first) = names.first().filter(|_| !quiet) {
                let more = if names.len() > 1 { format!(" and {} more", names.len() - 1) } else { String::new() };
                self.toast(&format!("{first}{more}"), text, "ok");
            }
        }
    }

    fn mods_mark(&self) -> Mark {
        let folder = self.manager.settings().mods();
        let mark = folder.as_deref().filter(|folder| folder.is_dir()).map(mirror::mark).unwrap_or_default();
        (folder, mark)
    }

    /// Mods that are put into the folder, or taken out of it, while Nyxara is open. Returns when Nyxara closes.
    pub(super) fn watch_mods(self: &Arc<Self>) {
        let mut last = self.mods_mark();
        while !self.rest.wait(Duration::from_secs(3)) {
            let now = self.mods_mark();
            if now != last {                             // still being copied: wait until it stays the same
                last = now;
            } else if self.folder_mark.lock().as_ref() != Some(&now) {
                self.look_again();
            }
        }
    }

    pub fn by_hand(self: &Arc<Self>) -> Result<Value> {
        {
            let _only = self.manager.alone();
            self.look_by_hand();
        }
        self.push();
        Ok(self.hand.lock().iter().map(|item| json!({
            "key": item.key, "n": item.name, "where": if item.in_mods { "Mods folder" } else { "Game folder" }, "x": item.note, "z": item.size, "ok": !matches!(item.state, State::Broken | State::Helper),
        })).collect())
    }

    pub fn hand_do(self: &Arc<Self>, key: String, what: String) -> Result<()> {
        let item = self.hand.lock().iter().find(|item| item.key == key).cloned().ok_or_else(|| anyhow!("That file isn't there any more."))?;
        {
            let _only = self.manager.alone();
            match what.as_str() {
                "add" => { let one = self.manager.take_found_over(&item)?; self.installed(one, None)?; }
                "away" => { self.manager.set_found_aside(&item)?; }
                "keep" => self.manager.change(|mine| mine.ignored_files.push(key))?,
                _ => {}
            }
            self.look_by_hand();
        }
        self.push();
        Ok(())
    }

    // ------------------------------------------------------------ putting mods into the game
    pub fn deploy(self: &Arc<Self>) -> Result<Value> {
        let mm = &self.manager;
        let (count, states) = {
            let _only = mm.alone();
            if self.session.lock().is_some() {
                bail!("Close the game first.");
            }
            if !mm.can_place() {
                return Ok(json!({"need": "game"}));
            }
            let (mods, resolution) = (mm.mods()?, mm.resolve()?);
            if let Some(issue) = resolution.errors().next() {
                let name = mods.get(&issue.id).map_or(issue.id.as_str(), |one| &one.name);
                return Ok(json!({"need": "fix", "mod": issue.id, "x": format!("{name}: {}", sentence(issue, &mods))}));
            }
            self.busy("deploy", true);
            let done = (|| {
                let count = self.pending_rows(&resolution, &mods, &mm.state.journal()?, true).len();
                mm.deploy(false)?;
                self.empty_trash()?;
                Ok::<_, nyxara_core::error::Error>((count, mm.check_ready(true)?))       // reads every file back from where it is now
            })();
            self.busy("deploy", false);
            done?
        };
        self.push();
        let mut result = json!({"n": count, "undo": mm.can_undo_deploy()});
        if let Some((id, state)) = states.iter().find(|(_, state)| state.level != "ok") {
            let name = mm.get_mod(id).map(|one| one.name).unwrap_or(id.clone());
            for (key, value) in [("mod", id.clone()), ("t", state.short.clone()), ("x", format!("{name}: {}", state.long)), ("fix", state.fix.into())] { result[key] = value.into(); }
        }
        Ok(result)
    }

    pub fn undo_deploy(self: &Arc<Self>) -> Result<()> {
        {
            let _only = self.manager.alone();
            self.manager.undo_deploy()?;
        }
        self.push();
        Ok(())
    }

    /// Take every mod out of the game. They stay in the library.
    pub fn clean_game(self: &Arc<Self>) -> Result<usize> {
        let count = {
            let _only = self.manager.alone();
            self.manager.purge()?
        };
        self.push();
        Ok(count)
    }

    // ------------------------------------------------------------ files that several mods bring
    fn clash(&self, key: &str) -> Result<(nyxara_manager::resolver::Resolution, Mods)> {
        let (resolution, mods) = (self.manager.resolve()?, self.manager.mods()?);
        if !resolution.conflicts.contains_key(key) {
            bail!("These mods don't share that file any more.");
        }
        Ok((resolution, mods))
    }

    pub fn conflict(self: &Arc<Self>, key: String) -> Result<Value> {
        let _only = self.manager.alone();
        let (resolution, mods) = self.clash(&key)?;
        let about = self.manager.differences(&key, &resolution, &mods)?;
        let rows = about.rows.map(|rows| rows.into_iter().map(|row| json!({"name": row.name, "one": row.one, "two": row.two})).collect::<Vec<_>>());
        Ok(json!({"mods": about.mods, "rows": rows, "picked": about.picked.iter().map(|&later| u8::from(later)).collect::<Vec<_>>(), "saved": about.saved, "auto": can_merge(&key)}))
    }

    pub fn save_picks(self: &Arc<Self>, key: String, picked: Option<Vec<u8>>) -> Result<()> {
        {
            let _only = self.manager.alone();
            self.clash(&key)?;
            let picked: Option<Vec<bool>> = picked.map(|picked| picked.into_iter().map(|one| one != 0).collect());
            self.manager.set_picks(&key, picked.as_deref())?;
        }
        self.push();
        Ok(())
    }

    /// Combine both versions by itself. Returns the places where both mods changed the same value.
    pub fn combine(self: &Arc<Self>, key: String, on: bool) -> Result<Vec<String>> {
        let mut clashes = Vec::new();
        {
            let _only = self.manager.alone();
            let (resolution, mods) = self.clash(&key)?;
            if on { clashes = self.manager.preview_merge(&key, &resolution, &mods)?.clashes; }
            self.manager.set_merge(&key, on)?;
            if on { self.manager.edit_profile(|profile| { profile.picks.remove(&key); })?; }
        }
        self.push();
        clashes.truncate(20);
        Ok(clashes)
    }

    // ------------------------------------------------------------ which mod is it?
    /// `answer`: start, bad (the problem is still there), good, or stop.
    pub fn find_broken(self: &Arc<Self>, answer: String) -> Result<Value> {
        let found = {
            let _only = self.manager.alone();
            match answer.as_str() {
                "start" => { self.manager.start_hunt()?; None }
                "stop" => { self.manager.stop_hunt()?; None }
                "bad" | "good" if self.manager.hunt().is_some() => self.manager.answer_hunt(answer == "good")?,
                _ => None,
            }
        };
        self.push();
        Ok(match found {
            Some(id) => json!({"done": true, "n": self.manager.state.get_mod(&id)?.map(|one: Mod| one.name).unwrap_or_default()}),
            None => json!({"done": false}),
        })
    }
}
