//! Puts the files of mods where they are loaded from, and takes them out again.
//!
//! Every step is written into a journal first, what was there before is kept, and a file that a running program holds is left as it is
//! until the next time. The game folder itself is never written to, unless the launcher lies in it.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::library::{is_hook, other_package, sits_beside};
use nyxara_manager::manager::Manager;
use nyxara_manager::manifest::cmp_version;
use nyxara_manager::places::{in_vise, Layout};
use nyxara_manager::records::Mod;
use nyxara_manager::resolver::Resolution;
use nyxara_manager::state::{Entry, Known};
use nyxara_manager::util::{self, file_hash, sha256_file, token};
use nyxara_manager::{config, windows};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Marks a file that goes into the mods folder.
pub const MODS: &str = "@mods/";
/// Marks a file that goes beside the program that runs the game.
pub const PROGRAM: &str = "@runner/";
/// Marks a file for VISE: beside the mods folder, in the folders that VISE has beside itself.
pub const VISE: &str = "@vise/";
/// Where the places are noted whose file could not be replaced the last time.
pub const HELD: &str = "held_files";
/// Ending of a file that a running program still uses. Nothing loads files called that.
pub const ASIDE: &str = ".nyxara-old";
const CRITICAL: [&str; 4] = [".exe", ".dll", ".ini", ".cfg"];

/// Whether a file goes anywhere but into the game folder.
pub fn outside(rel: &str) -> bool {
    [MODS, PROGRAM, VISE].iter().any(|mark| rel.starts_with(mark))
}

pub fn unmarked(rel: &str) -> &str {
    [MODS, PROGRAM, VISE].iter().find_map(|mark| rel.strip_prefix(mark)).unwrap_or(rel)
}

/// Another program holds this file so firmly that it can neither be deleted nor renamed.
#[derive(Debug)]
pub struct InUse(pub PathBuf);

impl fmt::Display for InUse {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{} is in use by the game or another program. Close it, then try again.", disk::name(&self.0))
    }
}

impl std::error::Error for InUse {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    New,
    Overwrite,
    /// Held back: the game was updated and nobody said that this script works with it.
    Held,
    /// It is called like the game's own program.
    RefusedExe,
    NoRunner,
    /// Another tool has a file there already.
    Taken,
    /// Another mod's file is used.
    Overridden,
    /// It would replace a file of the game itself.
    GameFile,
}

impl Action {
    /// The file stays out of the game for now.
    pub fn waits(self) -> bool {
        !matches!(self, Action::New | Action::Overwrite)
    }
}

/// One file of a mod, and what would happen to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub rel: String,
    /// Its place in the mod.
    pub file: String,
    pub id: String,
    pub kind: String,
    pub action: Action,
    pub sha: String,
    pub hash_algorithm: String,
    /// Where it is taken from, when not from the mod: a file that several mods were combined to.
    pub source: Option<PathBuf>,
}

type Mods = IndexMap<String, Mod>;

/// The folder a file is in, in small letters, as the journal and the baseline know it.
fn folder_of(rel: &str) -> String {
    rel.rsplit_once('/').map_or(".", |(folder, _)| folder).to_lowercase()
}

impl Manager {
    fn game(&self) -> Result<PathBuf> {
        self.settings().game().filter(|game| game.is_dir()).ok_or_else(|| anyhow!("Game folder is not set or does not exist."))
    }

    /// The mods folder is enough for most mods: it can be filled before the game folder is known.
    fn game_if_any(&self) -> Result<Option<PathBuf>> {
        let mine = self.settings();
        if !mine.mods_dir.is_empty() && !config::has_game(&mine.game_dir) { Ok(None) } else { self.game().map(Some) }
    }

    fn root_of(&self, rel: &str) -> Result<PathBuf> {
        let mine = self.settings();
        if rel.starts_with(PROGRAM) {
            mine.runner().ok_or_else(|| anyhow!("The folder of the program that runs your game is not set."))
        } else if rel.starts_with(VISE) {
            if mine.own_folders { Ok(config::own_folder()) } else { config::Settings::path(&mine.vise_dir).ok_or_else(|| anyhow!("The folder of VISE is not set.")) }
        } else if rel.starts_with(MODS) {
            mine.mods().ok_or_else(|| anyhow!("The mods folder is not set."))
        } else {
            self.game()
        }
    }

    /// Where a file of the journal or of a plan lies.
    pub fn place(&self, rel: &str) -> Result<PathBuf> {
        Ok(self.root_of(rel)?.join(unmarked(rel)))
    }

    /// Whether the launcher lies in the game folder itself: then that folder is the launcher's too.
    fn launcher_is_game(&self) -> Result<bool> {
        Ok(match (self.settings().runner(), self.game_if_any()?) {
            (Some(runner), Some(game)) => util::resolve(runner) == util::resolve(game),
            _ => false,
        })
    }

    /// Of a shared loader the newest one stays, because older plugins work with it. Otherwise the load order decides. A copy that does
    /// not say its version, such as a stand-in that another mod brings along, never replaces one that does.
    fn second_wins(&self, one: &Item, two: &Item, order: &[String]) -> bool {
        if is_hook(&one.rel) && one.rel.to_lowercase().ends_with(".dll") {
            let [first, second] = [one, two].map(|item| windows::file_version(&self.paths.files(&item.id).join(&item.file)));
            match (first.is_empty(), second.is_empty()) {
                (false, false) if !cmp_version(&first, &second).is_eq() => return cmp_version(&first, &second).is_lt(),
                (false, true) => return false,
                (true, false) => return true,
                _ => {}
            }
        }
        let place = |item: &Item| order.iter().position(|id| *id == item.id);
        place(two) > place(one)
    }

    /// Where a mod's file belongs. `own` holds the files that only exist because of Nyxara, `layout` is that of the whole mod.
    ///
    /// What VISE loads goes into folders like its own (`places` has the rules), from where it gets links. Everything else goes into the
    /// mods folder: plugins straight into it, because VODKA, larp and ViceHook do not look into folders in there, and Lua mods into
    /// scripts/<mod>. Nothing goes into the game folder: a file that would replace one of the game's own comes back as it is, and the
    /// plan leaves it out.
    pub fn target(&self, rel: &str, own: &HashSet<String>, source: Option<&Path>, layout: &Layout) -> Result<String> {
        let packed = matches!(disk::ending(rel).as_str(), ".rpf" | ".ttpf");
        if !self.settings().vise_dir.is_empty() {
            if let Some(place) = in_vise(rel, layout, source) {
                return Ok(format!("{VISE}{place}"));
            }
        }
        if !packed && self.game_if_any()?.is_some_and(|game| game.join(rel).is_file()) && !own.contains(&rel.to_lowercase()) {
            return Ok(rel.into());                       // takes the place of a file of the game
        }
        let mut rest = rel;
        for start in ["mods/", "plugins/", layout.hooked.as_deref().unwrap_or("")] {
            if rest.to_lowercase().starts_with(&start.to_lowercase()) {
                rest = rest.get(start.len()..).unwrap_or(rest);      // the last one: a folder around the plugin, with its settings
            }
        }
        let inside = packed && !rest.to_lowercase().starts_with("rpf/");         // the loader uses these instead of the game's own
        Ok(format!("{MODS}{}{rest}", if inside { "rpf/" } else { "" }))
    }

    // ------------------------------------------------------------ the clean game
    /// Note how the files of the game look. It has to be a clean one.
    pub fn snapshot_baseline(&self) -> Result<usize> {
        let game = self.game()?;
        if !self.state.journal()?.is_empty() {
            bail!("Purge mods first: the baseline must be taken on a clean install.");
        }
        let rows = disk::walk(&game).iter().map(|path| {
            let rel = disk::below(path, &game);
            let critical = !rel.contains('/') && CRITICAL.contains(&disk::ending(path).as_str());
            Ok(Known { sha: critical.then(|| sha256_file(path)).transpose()?, size: disk::size(path)?, rel })
        }).collect::<Result<Vec<_>>>()?;
        self.state.set_baseline(&rows)?;
        let build = self.build();
        self.log(&format!("Baseline stored: {} files, build {} {}", rows.len(), if build.hash.is_empty() { "unknown" } else { util::cut(&build.hash, 12) }, build.version));
        self.change(|mine| (mine.build_hash, mine.build_version) = (build.hash.clone(), build.version.clone()))?;
        Ok(rows.len())
    }

    /// Files of the game that are missing or changed since then.
    pub fn verify(&self) -> Result<Vec<(String, &'static str)>> {
        let game = self.game()?;
        let ours: HashSet<String> = self.state.journal()?.iter().map(|entry| entry.rel.to_lowercase()).collect();
        let mut found = Vec::new();
        for one in self.state.baseline()?.into_iter().filter(|one| !ours.contains(&one.rel.to_lowercase())) {
            let path = game.join(&one.rel);
            if !path.exists() {
                found.push((one.rel, "missing"));
            } else if one.sha.is_some() && one.sha != Some(sha256_file(&path)?) {
                found.push((one.rel, "modified"));
            }
        }
        Ok(found)
    }

    /// Files of mods that vanished or were changed since they were put in place.
    pub fn integrity(&self) -> Result<Vec<(String, &'static str)>> {
        let mut found = Vec::new();
        for entry in self.state.journal()? {
            let path = self.place(&entry.rel)?;
            if entry.status != "done" {
                found.push((entry.rel, "incomplete"));
            } else if !path.exists() {
                found.push((entry.rel, "missing"));
            } else if file_hash(&path, &entry.hash_algorithm, &self.state)? != entry.sha {
                found.push((entry.rel, "altered"));
            }
        }
        Ok(found)
    }

    /// Files in the game folder that belong neither to the clean game nor to a mod.
    pub fn orphans(&self) -> Result<Vec<String>> {
        let game = self.game()?;
        let mut known: HashSet<String> = self.state.baseline()?.iter().map(|one| one.rel.to_lowercase()).collect();
        known.extend(self.state.journal()?.iter().map(|entry| entry.rel.to_lowercase()));
        if known.is_empty() {
            return Ok(Vec::new());
        }
        Ok(disk::walk(&game).iter().map(|path| disk::below(path, &game)).filter(|rel| !known.contains(&rel.to_lowercase())).collect())
    }

    // ------------------------------------------------------------ the plan
    /// What would happen to every file of the mods that are on.
    pub fn plan(&self, res: &Resolution, mods: &Mods) -> Result<Vec<Item>> {
        let (mine, journal, merged) = (self.settings(), self.state.journal()?, self.merged_files(res, mods)?);
        let own: HashSet<String> = journal.iter().filter(|entry| entry.backup.is_none()).map(|entry| entry.rel.to_lowercase()).collect();
        let inside: HashSet<&str> = journal.iter().map(|entry| entry.mod_id.as_str()).collect();
        let launcher_is_game = self.launcher_is_game()?;
        // whether each mod sits beside the program, and its layout. A mod that is not the one it is called stays out.
        let mut about: HashMap<&str, (bool, Layout)> = HashMap::new();
        for id in res.order.iter().filter(|id| inside.contains(id.as_str()) || other_package(&mods[*id]).is_none()) {
            let (one, folder) = (&mods[id], self.paths.files(id));
            about.insert(id, (sits_beside(one), Layout::of(one.files.keys().map(String::as_str), |rel| Some(folder.join(rel)))));
        }
        let (mut items, mut taken) = (Vec::new(), HashSet::new());
        for (key, winner) in &res.winners {
            // Mods only compete for a file when it would lie in the same place: VISE has a ViceHook.dll of its own beside the
            // launcher, and the real one stays in the mods folder.
            let mut wins: IndexMap<String, Item> = IndexMap::new();
            let all = res.conflicts.get(key).map_or(std::slice::from_ref(winner), Vec::as_slice);
            for id in all {
                let Some((beside, layout)) = about.get(id.as_str()) else { continue };
                let rel = mods[id].file_like(key).unwrap_or(&res.rels[key]);
                // A mod that its program loads by itself goes beside the launcher, never into the game folder unless the launcher is there.
                let place = match (beside, launcher_is_game) {
                    (true, true) => rel.to_string(),
                    (true, false) => format!("{PROGRAM}{rel}"),
                    _ => self.target(rel, &own, Some(&self.paths.files(id).join(rel)), layout)?,
                };
                let file = &mods[id].files[rel];
                let item = Item {
                    file: rel.into(), id: id.clone(), kind: file.kind.clone(), action: Action::New, sha: file.sha.clone(), hash_algorithm: file.hash_algorithm.clone(), source: None, rel: place,
                };
                let spot = item.rel.to_lowercase();
                if wins.get(&spot).is_none_or(|other| self.second_wins(other, &item, &res.order)) { wins.insert(spot, item); }
            }
            for mut item in wins.into_values() {
                let (beside, spot) = (about[item.id.as_str()].0, item.rel.to_lowercase());
                item.action = if item.rel.starts_with(PROGRAM) && mine.runner_dir.is_empty() || item.rel.starts_with(MODS) && mine.mods_dir.is_empty() {
                    Action::NoRunner
                } else if !outside(&item.rel) && !(beside && launcher_is_game) {
                    Action::GameFile
                } else if item.rel.starts_with(PROGRAM) && !own.contains(&spot) && spot.ends_with(".dll") && self.place(&item.rel)?.exists() {
                    taken.insert(item.id.clone());       // another tool's DLL, such as an upscaler: never replaced
                    Action::Taken
                } else if item.file.eq_ignore_ascii_case(&mine.exe_name) {
                    Action::RefusedExe
                } else if item.kind == "script" && res.blocked_scripts.contains(&item.id) {
                    Action::Held
                } else if self.place(&item.rel)?.exists() {
                    Action::Overwrite
                } else {
                    Action::New
                };
                if let Some((source, sha)) = merged.get(key).filter(|_| item.id == *winner && !item.action.waits()) {
                    (item.source, item.sha, item.hash_algorithm) = (Some(source.clone()), sha.clone(), "sha256".into());
                }
                items.push(item);
            }
        }
        let mut chosen: HashMap<String, usize> = HashMap::new();
        for at in 0..items.len() {
            if taken.contains(&items[at].id) {
                items[at].action = Action::Taken;        // half a mod is of no use
            } else if !items[at].action.waits() {        // "mods/x.dll" and "x.dll" end up in the same place
                let spot = items[at].rel.to_lowercase();
                let loser = match chosen.get(&spot) {
                    Some(&other) if self.second_wins(&items[other], &items[at], &res.order) => Some(other),
                    Some(_) => Some(at),
                    None => None,
                };
                if loser != Some(at) { chosen.insert(spot, at); }
                if let Some(loser) = loser { items[loser].action = Action::Overridden; }
            }
        }
        Ok(items)
    }

    // ------------------------------------------------------------ putting mods in place
    /// Do what the plan says. Files that did not change since the last time stay as they are.
    pub(crate) fn put_in_place(&self, res: &Resolution, mods: &Mods, force: bool) -> Result<Vec<Item>> {
        let (plan, mine) = (self.plan(res, mods)?, self.settings());
        if !force && res.errors().next().is_some() {
            bail!("Fix these first:\n{}", res.errors().map(|issue| format!("  [{}] {}", issue.id, issue.message)).collect::<Vec<_>>().join("\n"));
        }
        // The game folder is only written to when the launcher itself lies in it; otherwise it is not even looked at.
        if plan.iter().any(|item| !outside(&item.rel) && !item.action.waits()) && !windows::can_write(&self.game()?) {
            bail!("The folder of your launcher is not writable. Run the manager as administrator (start it with --elevate) or move it out of Program Files.");
        }
        if let Some(folder) = mine.mods().filter(|_| plan.iter().any(|item| item.rel.starts_with(MODS))) {
            disk::make_dir(&folder)?;
            if !windows::can_write(&folder) { bail!("The mods folder is not writable: {}", folder.display()); }
        }
        if plan.iter().any(|item| item.rel.starts_with(PROGRAM) && !item.action.waits()) && !mine.runner().is_some_and(|folder| windows::can_write(&folder)) {
            bail!("The folder of your launcher is not writable: {}", mine.runner_dir);
        }
        self.sweep_aside()?;
        let wanted: HashMap<String, &Item> = plan.iter().filter(|item| !item.action.waits()).map(|item| (item.rel.to_lowercase(), item)).collect();
        let (kept, mut held) = self.clear_outdated(&wanted)?;
        let (run, mut placed) = (token(12), 0);
        self.state.deployment_start(&run, &mine.active_profile, &self.build().hash)?;
        let done = plan.iter().try_for_each(|item| -> Result<()> {
            let spot = item.rel.to_lowercase();
            match item.action {
                Action::RefusedExe => self.warn(&format!("Refusing to overwrite game executable ({})", item.id)),
                Action::Held => self.warn(&format!("Held back {} ({}): build changed", item.rel, item.id)),
                Action::Overridden => self.log(&format!("{} of {} is replaced by another mod's", item.file, item.id)),
                Action::NoRunner => self.warn(&format!("Left out {} ({}): your launcher's folder is not known", item.file, item.id)),
                Action::Taken => self.warn(&format!("Left out {} ({}): its place is taken", item.file, item.id)),
                Action::GameFile => self.warn(&format!("Left out {} ({}): it would replace a file of the game itself, and Nyxara never changes those", item.file, item.id)),
                Action::New | Action::Overwrite if kept.contains(&spot) || held.contains(&spot) => {}
                Action::New | Action::Overwrite => match self.put(&run, item) {
                    Ok(()) => placed += 1,
                    Err(error) if error.is::<InUse>() => { held.insert(spot); }      // one file must not keep all the other mods out
                    Err(error) => return Err(error),
                },
            }
            Ok(())
        }).and_then(|()| self.state.deployment_finish(&run, "committed"));
        if let Err(error) = done {
            self.error(&format!("Deploy failed ({error}); rolling back."));
            self.state.deployment_finish(&run, "failed")?;
            if let Err(second) = self.take_all_out() {   // what went wrong first is what the user has to know
                self.warn(&second.to_string());
            }
            return Err(error);
        }
        for rel in &held {
            self.warn(&format!("{} is in use by the game or another program, so it was left as it is. Deploy again after closing it.", disk::name(rel)));
        }
        self.state.set_note(HELD, &held)?;
        self.log(&format!("Deployed {placed} files, left {} as they were, from {} mods ({} conflicts resolved by load order).", kept.len(), res.order.len(), res.conflicts.len()));
        Ok(plan)
    }

    /// Delete a file, also one that a program is running from. Windows does not delete a DLL that the game has loaded, but it lets it be
    /// renamed: the game goes on with the old one, the new one takes its place, and `sweep_aside` deletes the old one later.
    pub(crate) fn take_away(&self, path: &Path) -> Result<()> {
        for _ in 0..10 {
            if disk::remove(path).is_ok() {
                return Ok(());
            }
            if let Ok(mut rights) = path.symlink_metadata().map(|about| about.permissions()) {
                if rights.readonly() && !disk::is_link(path) {
                    #[allow(clippy::permissions_set_readonly_false)]
                    rights.set_readonly(false);
                    if std::fs::set_permissions(path, rights).is_ok() && disk::remove(path).is_ok() { return Ok(()); }
                }
            }
            let aside = path.with_file_name(format!("{}.{}{ASIDE}", disk::name(path), token(8)));
            if std::fs::rename(path, &aside).is_ok() {
                let mut waiting: Vec<String> = self.state.note(ASIDE).unwrap_or_default();
                waiting.push(aside.to_string_lossy().into());
                return self.state.set_note(ASIDE, &waiting);
            }
            std::thread::sleep(Duration::from_millis(50));       // a virus scanner lets go of it in a moment
        }
        Err(InUse(path.into()).into())
    }

    /// Delete the files that `take_away` had to rename, as far as nothing uses them any more.
    pub(crate) fn sweep_aside(&self) -> Result<()> {
        let waiting: Vec<String> = self.state.note(ASIDE).unwrap_or_default();
        let left: Vec<&String> = waiting.iter().filter(|name| name.ends_with(ASIDE) && disk::remove(name).is_err()).collect();
        if left.len() != waiting.len() { self.state.set_note(ASIDE, &left)?; }
        Ok(())
    }

    fn base_folders(&self) -> Result<HashSet<String>> {
        Ok(self.state.baseline()?.iter().map(|one| folder_of(&one.rel)).collect())
    }

    /// Take out what has changed since the last time. Returns the places whose file can stay, and those whose file has to stay because a
    /// program holds it.
    fn clear_outdated(&self, wanted: &HashMap<String, &Item>) -> Result<(HashSet<String>, BTreeSet<String>)> {
        let (mut kept, mut held, known) = (HashSet::new(), BTreeSet::new(), self.base_folders()?);
        let links = self.settings().link_mode == "symlink";
        for entry in self.state.journal()?.iter().rev() {
            let (spot, path) = (entry.rel.to_lowercase(), self.place(&entry.rel)?);
            if let Some(item) = wanted.get(&spot).filter(|item| entry.status == "done" && entry.sha == item.sha && !kept.contains(&spot)) {
                if path.is_file() && disk::is_link(&path) == links && file_hash(&path, &entry.hash_algorithm, &self.state)? == entry.sha {
                    if entry.mod_id != item.id {         // another mod brings the very same file: only the owner changes
                        self.state.journal_owner(entry.seq, &item.id)?;
                    }
                    kept.insert(spot);
                    continue;
                }
            }
            match self.undo(entry, &known) {
                Ok(()) => self.state.journal_remove(entry.seq)?,
                Err(error) if error.is::<InUse>() => { held.insert(spot); }
                Err(error) => return Err(error),
            }
        }
        Ok((kept, held))
    }

    fn put(&self, run: &str, item: &Item) -> Result<()> {
        let (rel, id, algorithm) = (&item.rel, &item.id, item.hash_algorithm.as_str());
        let (root, target) = (self.root_of(rel)?, self.place(rel)?);
        let from = item.source.clone().unwrap_or_else(|| self.paths.files(id).join(&item.file));
        if target.ancestors().take_while(|path| *path != root).any(disk::is_link) {
            bail!("Refusing to write through a symlink: {rel}");
        }
        if !target.parent().is_some_and(|folder| util::is_within(folder, &root)) {
            bail!("Refusing target outside its folder: {rel}");
        }
        if !from.is_file() {
            bail!("Staged file missing: {id}/{rel}");
        }
        if file_hash(&from, algorithm, &self.state)? != item.sha {
            bail!("Staged file is corrupt or changed since install: {id}/{rel}");
        }
        let before = self.paths.backups().join(rel);
        let backup = target.exists().then_some(rel.as_str());
        if backup.is_some() {
            disk::copy(&target, &before)?;
        }
        let seq = self.state.journal_add(run, rel, id, &item.sha, backup, algorithm)?;       // written ahead
        disk::make_parent(&target)?;
        if let Err(error) = self.take_away(&target) {    // nothing has changed yet
            self.state.journal_remove(seq)?;
            if backup.is_some() { disk::remove(&before)?; }
            return Err(error);
        }
        let linked = match self.settings().link_mode.as_str() {
            "hardlink" => std::fs::hard_link(&from, &target).is_ok(),
            "symlink" => windows::symlink(&from, &target).is_ok(),       // needs Developer Mode or the rights of an administrator
            _ => false,
        };
        if !linked {
            if util::copy_hashed(&from, &target, algorithm)? != item.sha {
                bail!("Verification failed for {rel}: staged copy is corrupt");
            }
        }
        if algorithm == "blake3" {
            let about = disk::about(&target)?;
            self.state.set_fingerprint(&target, about.len(), disk::changed(&about), algorithm, &item.sha)?;
        }
        self.state.journal_mark(seq, "done")
    }

    // ------------------------------------------------------------ taking them out
    /// Take every mod out again. A file that a program holds stays noted, so the next time takes it out.
    pub(crate) fn take_all_out(&self) -> Result<usize> {
        let entries = self.state.journal()?;
        if entries.is_empty() {
            return Ok(0);
        }
        self.game_if_any()?;
        self.sweep_aside()?;
        let (known, mut held) = (self.base_folders()?, None);
        for entry in entries.iter().rev() {
            match self.undo(entry, &known) {
                Ok(()) => self.state.journal_remove(entry.seq)?,
                Err(error) if error.is::<InUse>() => held = Some(error),
                Err(error) => return Err(error),
            }
        }
        if let Some(error) = held {
            return Err(error);
        }
        self.state.set_note(HELD, &[(); 0])?;
        self.log(&format!("Purged {} files; game folder restored to vanilla.", entries.len()));
        Ok(entries.len())
    }

    fn undo(&self, entry: &Entry, known: &HashSet<String>) -> Result<()> {
        let (root, target) = (self.root_of(&entry.rel)?, self.place(&entry.rel)?);
        let backup = entry.backup.as_ref().map(|rel| self.paths.backups().join(rel)).filter(|path| path.exists());
        if disk::is_link(&target) {
            self.take_away(&target)?;                    // our own link; the file of the mod stays
        } else if target.exists() {
            let now = file_hash(&target, &entry.hash_algorithm, &self.state)?;
            let original = now != entry.sha && match &backup {
                Some(path) => file_hash(path, &entry.hash_algorithm, &self.state)? == now,       // still in place: this run was cut short
                None => false,
            };
            if !original {
                if now != entry.sha {
                    disk::copy(&target, self.paths.quarantine().join(format!("{}_{}", util::now("%Y%m%d_%H%M%S"), disk::name(&target))))?;
                    self.warn(&format!("{} changed since deploy; copy kept in quarantine", entry.rel));
                }
                self.take_away(&target)?;
            }
        }
        if let Some(backup) = backup {
            if !target.exists() { disk::copy(&backup, &target)?; }
            disk::remove(&backup)?;
        }
        let mut folder = target.parent();
        while let Some(at) = folder.filter(|at| *at != root && disk::is_empty(at) && !known.contains(&disk::below(at, &root).to_lowercase())) {
            std::fs::remove_dir(at).about(at)?;
            folder = at.parent();
        }
        Ok(())
    }

    /// Undo a run that never came to its end, because of a crash or a power cut.
    pub(crate) fn recover(&self) -> Result<bool> {
        if self.state.journal()?.is_empty() || self.state.last_deployment()?.is_none_or(|status| status == "committed") {
            return Ok(false);
        }
        self.warn("Previous deployment was interrupted; rolling back.");
        self.take_all_out()?;
        Ok(true)
    }
}
