//! Profiles: several lists of mods beside each other, their pictures, and sending one to a friend.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{App, Kinds};
use nyxara_manager::downloads::{self, is_repo, Asset};
use nyxara_manager::library::repo_of;
use nyxara_manager::manager::Mods;
use nyxara_manager::share::{self, Wanted};
use nyxara_manager::{disk, pictures, util};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

const PACKS: Kinds = &[("Nyxara profiles", &["g6pack", "json"])];
const PICTURES: Kinds = &[("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])];
const MOST_PICTURE: u64 = 60_000_000;
const DEFAULT: &str = "default";

/// The installed mod that a mod of a code is.
fn same(wanted: &Wanted, mods: &Mods) -> Option<String> {
    let by_page = mods.iter().find(|(_, one)| !wanted.url.is_empty() && one.origin("url") == wanted.url || !wanted.repo.is_empty() && repo_of(one).eq_ignore_ascii_case(&wanted.repo));
    by_page.map(|(id, _)| id.clone()).or_else(|| mods.get(&wanted.id).filter(|one| one.name == wanted.name).map(|_| wanted.id.clone()))
}

impl App {
    pub(super) fn faces(&self) -> PathBuf {
        self.manager.paths.root.join("profile_pictures")
    }

    /// A name that no other profile has.
    fn free_name(&self, name: &str) -> Result<String> {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        if !pattern!(r"^[A-Za-z0-9][A-Za-z0-9 _.-]*$").is_match(&name) || self.manager.profiles.file(&name).is_err() {
            bail!("Use letters, numbers, spaces, dots and dashes for a profile name, and start with a letter or a number.");
        }
        let taken: Vec<String> = self.manager.profiles.names().into_iter().map(|name| name.to_lowercase()).collect();
        let free = |name: &String| !taken.contains(&name.to_lowercase());
        Ok(Some(name.clone()).filter(free).unwrap_or_else(|| (2..).map(|number| format!("{name} {number}")).find(free).unwrap_or_default()))
    }

    pub fn new_profile(self: &Arc<Self>, name: String, source: Option<String>) -> Result<String> {
        let source = source.filter(|source| !source.is_empty());
        let name = {
            let _only = self.manager.alone();
            let name = self.free_name(&name)?;
            self.manager.profiles.create(&name, source.as_deref())?;
            let picture = source.and_then(|source| self.profile_notes().get(&source)?["picture"].as_str().map(str::to_string)).unwrap_or_default();
            if !picture.is_empty() { self.note_profile(&name, "picture", picture.into())?; }
            name
        };
        self.push();
        Ok(name)
    }

    pub fn use_profile(self: &Arc<Self>, name: String) -> Result<()> {
        if self.session.lock().is_some() {
            bail!("Close the game before you change profiles.");
        }
        {
            let _only = self.manager.alone();
            self.manager.switch_profile(&name)?;
        }
        self.push();
        Ok(())
    }

    pub fn rename_profile(self: &Arc<Self>, name: String, new: String) -> Result<String> {
        if name == DEFAULT {
            bail!("The default profile keeps its name. You can duplicate it under another one.");
        }
        let new = {
            let _only = self.manager.alone();
            let new = self.free_name(&new)?;
            self.manager.profiles.create(&new, Some(&name))?;
            self.change_notes(|notes| if let Some(about) = notes.shift_remove(&name) { notes.insert(new.clone(), about); })?;
            if self.manager.settings().active_profile == name { self.manager.switch_profile(&new)?; }
            self.manager.profiles.delete(&name)?;
            new
        };
        self.push();
        Ok(new)
    }

    pub fn delete_profile(self: &Arc<Self>, name: String) -> Result<()> {
        {
            let _only = self.manager.alone();
            if name == self.manager.settings().active_profile {
                bail!("Switch to another profile first, then you can delete this one.");
            }
            let kept = disk::read(self.manager.profiles.file(&name)?)?;
            self.manager.profiles.delete(&name)?;
            *self.deleted.lock() = Some((name, kept));
        }
        self.push();
        Ok(())
    }

    pub fn undelete_profile(self: &Arc<Self>) -> Result<()> {
        if let Some((name, kept)) = self.deleted.lock().take() {
            let _only = self.manager.alone();
            let file = self.manager.profiles.file(&name)?;
            if !file.exists() { disk::write(file, kept)?; }
        }
        self.push();
        Ok(())
    }

    pub fn profile_picture(self: &Arc<Self>, name: String, remove: Option<bool>) -> Result<bool> {
        if !self.manager.profiles.names().contains(&name) {
            bail!("That profile is gone.");
        }
        let mut picture = String::new();
        if !remove.unwrap_or(false) {
            let Some(file) = self.host.files("Choose a picture", PICTURES, false).pop() else { return Ok(false) };
            picture = format!("{}.jpg", (util::seconds_now() * 1000.0) as u64);
            let made = disk::size(&file).and_then(|size| if size > MOST_PICTURE { Err(anyhow!("too large")) } else { pictures::shrink(&disk::read(&file)?, &self.faces().join(&picture), 900) });
            if made.is_err() {
                bail!("That picture can't be used. Try a PNG, JPG or WebP file.");
            }
        }
        self.note_profile(&name, "picture", picture.into())?;
        self.push();
        Ok(true)
    }

    // ------------------------------------------------------------ files and codes
    pub fn save_profile(self: &Arc<Self>, name: String) -> Result<String> {
        let Some(target) = self.host.save("Save this profile", &format!("{name}.g6pack"), PACKS) else { return Ok(String::new()) };
        self.manager.profiles.export(&name, &target, &self.manager.mods()?)?;
        Ok(disk::name(target))
    }

    pub fn open_profile(self: &Arc<Self>) -> Result<Value> {
        let Some(file) = self.host.files("Choose a profile file", PACKS, false).pop() else { return Ok(json!({})) };
        let (name, missing) = {
            let _only = self.manager.alone();
            let (name, mods) = (self.manager.profiles.import(&file)?, self.manager.mods()?);
            let missing = self.manager.profiles.load(&name)?.mods.iter().filter(|entry| !mods.contains_key(&entry.id)).count();
            (name, missing)
        };
        self.push();
        Ok(json!({"n": name, "missing": missing}))
    }

    pub fn share_profile(self: &Arc<Self>, name: String) -> Result<Value> {
        let mods = self.manager.mods()?;
        let hidden = self.trash(&mods);
        let mut entries = self.manager.profiles.load_with(&name, &mods)?.mods;
        entries.retain(|entry| entry.enabled && !hidden.contains(&entry.id));
        let own: Vec<&String> = entries.iter().map(|entry| &mods[&entry.id]).filter(|one| one.origin("url").is_empty() && repo_of(one).is_empty()).map(|one| &one.name).collect();
        let by = if self.is_on("name") { self.chosen("who") } else { String::new() };
        Ok(json!({"code": share::write(&name, &entries, &mods, &by)?, "n": entries.len(), "own": own}))
    }

    /// What a code brings, before anything is done with it.
    pub fn read_code(self: &Arc<Self>, code: String) -> Result<Value> {
        let (pack, mods) = (share::read(&code)?, self.manager.mods()?);
        let rows: Vec<Value> = pack.mods.iter().map(|one| json!({"n": one.name, "have": same(one, &mods).is_some(), "from": if one.repo.is_empty() { &one.url } else { &one.repo }})).collect();
        Ok(json!({"n": pack.name, "by": pack.by, "rows": rows}))
    }

    /// Make the profile, switch on what is here already, and fetch the rest. What can't be fetched is listed with its page.
    pub fn use_code(self: &Arc<Self>, code: String) -> Result<Value> {
        let pack = share::read(&code)?;
        let (name, order) = {
            let _only = self.manager.alone();
            let bare = pattern!(r"[^A-Za-z0-9 _.-]+").replace_all(&pack.name, " ").trim_matches([' ', '.', '-', '_']).to_string();
            let (name, mods) = (self.free_name(if bare.is_empty() { "shared" } else { &bare })?, self.manager.mods()?);
            self.manager.profiles.create(&name, None)?;
            let mut profile = self.manager.profiles.load_with(&name, &mods)?;
            let order: Vec<(Option<String>, &Wanted)> = pack.mods.iter().map(|one| (same(one, &mods), one)).collect();
            for (id, one) in &order { if let Some(id) = id { profile.set_enabled(id, one.on); } }
            profile.reorder(&order.iter().filter_map(|(id, _)| id.clone()).collect::<Vec<_>>());
            self.manager.profiles.save(&profile)?;
            (name, order)
        };
        let (mut started, mut left) = (Vec::new(), Vec::new());
        for (_, one) in order.iter().filter(|(id, _)| id.is_none()) {
            match self.fetch_shared(one, &name) {
                Ok(number) => started.push(number),
                Err(error) => {
                    let page = if one.url.is_empty() && is_repo(&one.repo) { format!("https://github.com/{}", one.repo) } else { one.url.clone() };
                    left.push(json!({"n": one.name, "x": error.to_string().lines().next().unwrap_or(""), "url": page}));
                }
            }
        }
        self.push();
        Ok(json!({"n": name, "jobs": started, "left": left}))
    }

    fn fetch_shared(self: &Arc<Self>, one: &Wanted, profile: &str) -> Result<u64> {
        let key = self.key_of_page(&one.url).unwrap_or_default();
        let (files, version, about): (Vec<Asset>, String, Value);
        if !key.is_empty() {
            let known = self.look(&key, "")?;
            (files, version, about) = (known.files, known.release.map(|release| release.version).unwrap_or_default(), self.origin(&known.page));
        } else if is_repo(&one.repo) {
            let found = downloads::releases(&one.repo)?;
            let release = downloads::newest(&found).cloned().unwrap_or_default();
            let page = if one.url.is_empty() { format!("https://github.com/{}", one.repo) } else { one.url.clone() };
            let author = one.repo.split('/').next().unwrap_or("");
            (files, version, about) = (downloads::fitting(&release.files, &one.repo, self.runner()), release.version, json!({"title": one.name, "author": author, "url": page, "repo": one.repo}));
        } else {
            bail!("{}", if one.url.is_empty() { "This mod was added from a file, so only your friend has it." } else { "Get this one from its page." });
        }
        match &files[..] {
            [file] => self.get_file(&one.name, &key, file.clone(), about, &version, "", profile),
            [] => bail!("Get this one from its page."),
            _ => bail!("There is more than one file, so choose it yourself."),
        }
    }
}
