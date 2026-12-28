//! Browse: the mods that the sites list, their pages and pictures, and which of them are installed.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::App;
use nyxara_manager::catalog::{mod_key, page_for, same_mod, same_site, Catalog, Entry, SITES};
use nyxara_manager::downloads::{self, Asset, Project, Release};
use nyxara_manager::filters::{categories, choices};
use nyxara_manager::manager::Mods;
use nyxara_manager::records::Mod;
use nyxara_manager::util::human_size;
use nyxara_manager::{disk, mirror, pictures, runners};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use url::Url;

/// Between two looks for new versions of mods.
const TRACK_EVERY: Duration = Duration::from_secs(3 * 3600);
/// Pages that are read beside each other.
const READERS: usize = 6;

/// Where the files of a mod are.
#[derive(Clone, Default)]
pub(super) struct Looked {
    pub page: Entry,
    pub release: Option<Release>,
    pub files: Vec<Asset>,
    /// Projects that could be the mod, when its page does not say.
    possible: Vec<Project>,
    /// The site hands the file out itself.
    browser: bool,
}

pub(super) struct Shop {
    catalog: Catalog,
    pub entries: RwLock<Arc<IndexMap<String, Entry>>>,
    pages: RwLock<HashMap<String, Entry>>,
    covers: RwLock<HashMap<String, String>>,
    /// Sites that keep their list to themselves.
    away: Mutex<Vec<String>>,
    looked: Mutex<HashMap<String, Looked>>,
    reading: AtomicBool,
    matching: Mutex<()>,
    /// Which entry of the list is which installed mod, and for which mods and list that was found out.
    have: Mutex<(u64, Map<String, Value>)>,
    /// Updates that were announced already.
    told: Mutex<HashSet<String>>,
    /// Mods that wait for a loader that is being fetched.
    pub lacking: Mutex<HashSet<String>>,
    /// Loaders that were fetched since Nyxara was opened.
    pub fetched: Mutex<HashSet<String>>,
    pub jobs: Mutex<Vec<Arc<nyxara_manager::app::jobs::Job>>>,
    pub numbers: AtomicU64,
    pub watching: AtomicBool,
    /// Files in the downloads folder: their size and date, and whether they are still arriving.
    pub seen: Mutex<HashMap<PathBuf, (u64, i64)>>,
    /// Files on this computer that the user picked or dropped.
    pub dropped: Mutex<HashSet<PathBuf>>,
}

impl Shop {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            catalog: Catalog::new(folder), entries: Default::default(), pages: Default::default(), covers: Default::default(), away: Default::default(), looked: Default::default(),
            reading: AtomicBool::new(false), matching: Default::default(), have: Default::default(), told: Default::default(), lacking: Default::default(), fetched: Default::default(),
            jobs: Default::default(), numbers: AtomicU64::new(1), watching: AtomicBool::new(false), seen: Default::default(), dropped: Default::default(),
        }
    }

    /// What the page of an entry says, or as much as the list knows.
    fn page(&self, entry: &Entry) -> Entry {
        self.pages.read().get(&entry.key()).unwrap_or(entry).clone()
    }
}

impl App {
    /// The program that runs the game, by its short name.
    pub(super) fn runner(&self) -> &'static str {
        let mine = self.manager.settings();
        runners::runner_name(mine.mods().as_deref(), mine.runner().as_deref())
    }

    // ------------------------------------------------------------ the list
    /// The address of a small copy of a picture, made once and kept.
    fn cover(&self, address: &str, fetch: bool) -> String {
        if address.is_empty() {
            return String::new();
        }
        let small = self.shop.catalog.file("thumbs", address).with_extension("jpg");
        if !small.is_file() {
            let made = if fetch || self.shop.catalog.file("images", address).is_file() { self.shop.catalog.picture(address).and_then(|data| pictures::shrink(&data, &small, 640)) } else { return String::new() };
            if made.is_err() { return String::new(); }
        }
        format!("pic/{}", disk::stem(small))
    }

    fn shop_row(&self, entry: &Entry) -> Value {
        let (key, page) = (entry.key(), self.shop.page(entry));
        let groups: Map<String, Value> = categories(&page).into_iter().map(|name| (name.to_string(), json!(choices(&page, name)))).collect();
        json!({
            "key": key, "n": page.title, "by": page.author, "d": page.summary, "dl": page.downloads, "z": page.size, "v": page.version, "new": page.updated,
            "art": self.shop.covers.read().get(&key).cloned().unwrap_or_default(), "cats": groups, "sites": page.links.iter().collect::<Vec<_>>(),
            "more": page.sections.iter().take(12).collect::<Vec<_>>(), "pics": page.images.iter().take(10).collect::<Vec<_>>(), "ready": self.shop.pages.read().contains_key(&key),
        })
    }

    pub(super) fn shop_rows(&self) -> Value {
        let home = |name: &String| SITES.iter().find(|site| site.name == name).map_or("", |site| site.home);
        let entries = self.shop.entries.read().clone();
        json!({"rows": entries.values().map(|entry| self.shop_row(entry)).collect::<Vec<_>>(), "away": self.shop.away.lock().iter().map(|name| [name, home(name)]).collect::<Vec<_>>()})
    }

    /// Which entry of the list is which installed mod.
    pub(super) fn have(&self, mods: &Mods) -> Map<String, Value> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let (entries, mut hasher) = (self.shop.entries.read().clone(), DefaultHasher::new());
        entries.len().hash(&mut hasher);
        for (id, one) in mods { (id, &one.name, one.origin("url")).hash(&mut hasher); }
        let mut kept = self.shop.have.lock();
        if kept.0 != hasher.finish() {
            let known: Vec<_> = mods.iter().map(|(id, one)| (id, one.origin("url"), one.more.get("no_page") == Some(&json!(true)), mod_key(&one.name))).collect();
            let found = entries.iter().filter_map(|(key, entry)| {
                let title = mod_key(&entry.title);
                let is = known.iter().find(|(_, url, no_page, name)| entry.links.values().any(|link| link == url) || url.is_empty() && !no_page && same_mod(&title, name));
                is.map(|(id, ..)| (key.clone(), json!(id)))
            }).collect();
            *kept = (hasher.finish(), found);
        }
        kept.1.clone()
    }

    /// Last time's list comes from the disk first, so Browse is filled at once; then the sites are asked.
    pub(super) fn warm_shop(self: &Arc<Self>, refresh: bool) {
        if !refresh { self.use_list(self.shop.catalog.remembered(), IndexMap::new()); }
        match self.shop.catalog.load(refresh) {
            Ok((entries, problems)) => self.use_list(entries, problems),
            Err(error) => self.manager.warn(&format!("The mod list could not be prepared: {error}")),
        }
        self.match_mods();
        self.push();
        self.read_pages();
        self.match_mods();
    }

    fn use_list(&self, entries: Vec<Entry>, problems: IndexMap<String, String>) {
        if self.is_closing() || entries.is_empty() && !self.shop.entries.read().is_empty() { return; }
        for entry in &entries {
            let page = self.shop.catalog.saved(entry, true);
            let cover = self.cover(&page.as_ref().unwrap_or(entry).image, false);
            if let Some(page) = page { self.shop.pages.write().insert(entry.key(), page); }
            if !cover.is_empty() { self.shop.covers.write().insert(entry.key(), cover); }
        }
        *self.shop.entries.write() = Arc::new(entries.into_iter().map(|entry| (entry.key(), entry)).collect());
        *self.shop.away.lock() = problems.into_keys().collect();
        self.tell("shop", self.shop_rows());
    }

    /// Read the pages and pictures of the listed mods, a few at a time.
    fn read_pages(&self) {
        if self.shop.reading.swap(true, Ordering::AcqRel) { return; }
        let (entries, next) = (self.shop.entries.read().clone(), AtomicUsize::new(0));
        std::thread::scope(|scope| for _ in 0..READERS {
            scope.spawn(|| while let Some((key, entry)) = entries.get_index(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !self.is_closing()) {
                // what can't be read leaves the list's own information
                if let Ok(page) = self.shop.catalog.details(entry) { self.shop.pages.write().insert(key.clone(), page); }
                let cover = self.cover(&self.shop.page(entry).image, true);
                if !cover.is_empty() { self.shop.covers.write().insert(key.clone(), cover); }
                self.tell("entry", self.shop_row(entry));
            });
        });
        self.shop.reading.store(false, Ordering::Release);
    }

    pub fn refresh_shop(self: &Arc<Self>) -> Result<()> {
        self.beside(|app| { app.warm_shop(true); Ok(()) });
        Ok(())
    }

    fn listed(&self, key: &str) -> Result<Entry> {
        self.shop.entries.read().get(key).cloned().ok_or_else(|| anyhow!("This mod isn't in the list any more. Refresh it."))
    }

    pub(super) fn key_of_page(&self, address: &str) -> Option<String> {
        self.shop.entries.read().iter().find(|(_, entry)| !address.is_empty() && entry.links.values().any(|link| link == address)).map(|(key, _)| key.clone())
    }

    /// A picture of the gallery.
    pub fn picture(self: &Arc<Self>, key: String, number: usize) -> Result<String> {
        let address = self.shop.pages.read().get(&key).and_then(|page| page.images.get(number).cloned());
        Ok(address.map(|address| self.cover(&address, true)).unwrap_or_default())
    }

    pub fn open_site(self: &Arc<Self>, key: String, name: Option<String>) -> Result<()> {
        let entry = self.listed(&key)?;
        let link = name.and_then(|name| entry.links.get(&name).cloned()).or_else(|| entry.links.values().next().cloned());
        self.open_link(link.unwrap_or_default())
    }

    // ------------------------------------------------------------ the page of a mod that you have
    fn entry_of(&self, id: &str, one: &Mod) -> Option<Entry> {
        let (entries, address) = (self.shop.entries.read().clone(), one.origin("url"));
        let known = entries.values().find(|entry| !address.is_empty() && entry.links.values().any(|link| link == address));
        let listed_site = Url::parse(address).is_ok_and(|url| SITES.iter().any(|site| same_site(&url, site.host)));
        if known.is_some() || one.more.get("no_page") == Some(&json!(true)) || !(one.adopted.unwrap_or(false) || one.inferred) || listed_site {
            return known.cloned();
        }
        let mut names = vec![one.name.clone()];
        for rel in one.files.keys() {
            let (ending, parts) = (disk::ending(rel), rel.split('/').collect::<Vec<_>>());
            if ending == ".asi" || ending == ".dll" && one.files.len() == 1 {
                names.push(disk::stem(rel));
            } else if ending == ".lua" && parts.len() > 2 {
                names.push(parts[1].into());
            }
        }
        if let Some(found) = page_for(entries.values(), &names) {
            return Some(found.clone());
        }
        let folder = self.manager.paths.files(id);
        let named: HashSet<String> = one.files.keys().filter(|rel| [".asi", ".dll", ".lua"].contains(&disk::ending(rel).as_str())).flat_map(|rel| mirror::projects_in(&folder.join(rel))).collect();
        let pages = self.shop.pages.read();
        let mut found = pages.iter().filter(|(_, page)| !page.repo.is_empty() && named.contains(&page.repo.to_lowercase())).filter_map(|(key, _)| entries.get(key));
        found.next().filter(|_| found.next().is_none()).cloned()
    }

    /// Name, picture and description of a mod, exactly as its page has them. Nothing when the page itself could not be read.
    fn show_page(&self, id: &str, entry: &Entry) -> Result<Option<bool>> {
        let mut page = self.shop.page(entry);
        if !page.exact_title {
            page = self.shop.catalog.details(entry)?;
            if !page.exact_title {
                return Ok(None);
            }
            self.shop.pages.write().insert(entry.key(), page.clone());
        }
        let _ = if page.image.is_empty() { Ok(Vec::new()) } else { self.shop.catalog.picture(&page.image) };
        page.category = categories(&page).first().copied().unwrap_or("").into();
        if !page.on_github() { page.repo.clear(); }
        let link = page.links.values().next().cloned().unwrap_or_default();
        self.manager.describe(id, &page, &link, self.cover_file(&page).as_deref()).map(Some)
    }

    /// Find the pages of the mods in the list, on the same sites that Browse shows.
    pub(super) fn match_mods(self: &Arc<Self>) {
        let Some(_only) = self.shop.matching.try_lock().filter(|_| !self.shop.entries.read().is_empty()) else { return };
        let mut changed = false;
        for (id, one) in self.manager.mods().unwrap_or_default() {
            if self.is_closing() { return; }
            let Some(entry) = self.entry_of(&id, &one) else { continue };
            match self.show_page(&id, &entry) {
                Ok(new) => changed |= new.unwrap_or(false),
                Err(error) => self.manager.warn(&format!("The page of {} could not be read: {error}", one.name)),
            }
        }
        if changed { self.push(); }
    }

    /// Listed mods that fit these words or this address, the closest first.
    pub fn find_page(self: &Arc<Self>, mid: String, text: String) -> Result<Value> {
        let (one, entries) = (self.manager.get_mod(&mid)?, self.shop.entries.read().clone());
        let text = text.trim().to_lowercase();
        let rows: Vec<&Entry> = if text.starts_with("https://") || text.starts_with("http://") {
            let address = text.split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_string();
            entries.values().filter(|entry| entry.links.values().any(|link| link.trim_end_matches('/').to_lowercase() == address)).collect()
        } else {
            let wanted = if text.is_empty() { one.name.to_lowercase() } else { text };
            let words: HashSet<String> = mod_key(&wanted).into_iter().chain(pattern!(r"[a-z0-9]+").find_iter(&wanted).map(|word| word.as_str().to_string())).filter(|word| word.len() > 1).collect();
            let mut marks: Vec<(std::cmp::Reverse<usize>, usize, &String, &Entry)> = entries.iter().filter_map(|(key, entry)| {
                let title = pattern!(r"[^a-z0-9]+").replace_all(&self.shop.page(entry).title.to_lowercase(), " ").into_owned();
                let whole = title.replace(' ', "");
                let score: usize = words.iter().filter(|word| whole.contains(word.as_str())).map(String::len).sum();
                (score > 0).then_some((std::cmp::Reverse(score), title.len(), key, entry))
            }).collect();
            marks.sort_by_key(|(score, long, key, _)| (*score, *long, *key));
            marks.into_iter().take(8).map(|(.., entry)| entry).collect()
        };
        Ok(rows.into_iter().map(|entry| {
            let page = self.shop.page(entry);
            json!({"key": entry.key(), "n": if page.author.is_empty() { page.title } else { format!("{}, {}", page.title, page.author) }})
        }).collect())
    }

    /// This is the page of that mod. Without a key the mod has none, and Nyxara stops looking for it.
    pub fn link_page(self: &Arc<Self>, mid: String, key: String) -> Result<bool> {
        let mm = &self.manager;
        let Some(before) = mm.state.get_mod(&mid)? else { return Ok(false) };
        if !key.is_empty() {
            let entry = self.listed(&key)?;
            mm.edit_mod(&mid, |one| { one.origin.clear(); one.author.clear(); one.description.clear(); })?;
            if !matches!(self.show_page(&mid, &entry), Ok(Some(_))) {
                mm.state.save_mod(&before)?;
                bail!("The page of this mod could not be read. Try again later.");
            }
            self.push();
            return Ok(true);
        }
        mm.edit_mod(&mid, |one| {
            if let Some(picture) = one.thumbnail.take_if(|name| name.starts_with("page-")) { let _ = disk::remove(mm.paths.staging().join(&mid).join("docs").join(picture)); }
            if one.adopted.unwrap_or(false) {
                let file = one.files.keys().min_by_key(|rel| (![".asi", ".dll"].contains(&disk::ending(rel).as_str()), rel.to_string())).cloned().unwrap_or_default();
                let parts: Vec<&str> = file.split('/').collect();
                one.name = if file.eq_ignore_ascii_case("vicehook.dll") { "ViceHook".into() } else if parts.len() > 2 { parts[1].into() } else { disk::stem(&file) };
            }
            if one.origin("summary") == one.description { one.description.clear(); }
            if one.origin("author") == one.author { one.author.clear(); }
            one.origin.clear();
            one.more.insert("no_page".into(), true.into());
        })?;
        self.push();
        Ok(true)
    }

    // ------------------------------------------------------------ what an install would do
    /// What the page of a mod said, kept with the mod that is installed from it.
    pub(super) fn origin(&self, page: &Entry) -> Value {
        json!({"title": page.title, "author": page.author, "version": page.version, "summary": page.summary, "url": page.links.values().next(), "repo": if page.on_github() { &page.repo } else { "" }})
    }

    fn cover_file(&self, page: &Entry) -> Option<PathBuf> {
        (!page.image.is_empty()).then(|| self.shop.catalog.file("images", &page.image)).filter(|file| file.is_file())
    }

    pub(super) fn cover_of(&self, key: &str) -> Option<PathBuf> {
        let entry = self.shop.entries.read().get(key).cloned()?;
        self.cover_file(&self.shop.page(&entry))
    }

    /// Where the files of a mod are. Its page stays closed.
    pub(super) fn look(&self, key: &str, repo: &str) -> Result<Looked> {
        let entry = self.listed(key)?;
        let mut page = self.shop.catalog.details(&entry).unwrap_or_else(|_| self.shop.page(&entry));
        if !repo.is_empty() && !downloads::is_repo(repo) {
            bail!("That isn't a GitHub project.");
        }
        let (mut certain, mut possible) = (if !repo.is_empty() { repo.to_string() } else if page.on_github() { page.repo.clone() } else { String::new() }, Vec::new());
        if certain.is_empty() && page.hidden_project() {
            (certain, possible) = downloads::projects(&page.title, &page.author)?;
            if certain.is_empty() {                      // on its page, but it may be something else that the mod needs
                let linked = page.linked.iter().filter(|one| !possible.iter().any(|known| known.repo.eq_ignore_ascii_case(one))).map(|one| Project { repo: one.clone(), about: "Linked on the mod's page".into(), stars: 0 });
                possible = linked.collect::<Vec<_>>().into_iter().chain(possible).collect();
            }
        }
        let mut release = None;
        if !certain.is_empty() {
            release = downloads::newest(&downloads::releases(&certain)?).cloned();
            (page.repo, page.hosted) = (certain, "github.com".into());
        }
        let files = release.as_ref().map(|release| downloads::fitting(&release.files, &page.repo, self.runner())).unwrap_or_default();
        let browser = files.is_empty() && possible.is_empty() && !page.download.is_empty() && !page.on_github();
        let known = Looked { page, release, files, possible, browser };
        self.shop.looked.lock().insert(key.into(), known.clone());
        Ok(known)
    }

    pub fn look_up(self: &Arc<Self>, key: String, repo: Option<String>) -> Result<Value> {
        let Looked { page, release, files, possible, browser } = self.look(&key, repo.as_deref().unwrap_or(""))?;
        let why = if !files.is_empty() || !possible.is_empty() || browser { String::new() } else if page.on_github() { format!("{} has no finished download on GitHub yet.", page.repo) }
            else { "Its page does not say where the file is.".into() };
        let version = release.filter(|_| !files.is_empty()).map(|release| release.version.trim_start_matches(['v', 'V']).to_string()).filter(|version| !version.is_empty());
        Ok(json!({
            "v": version.unwrap_or(page.version.clone()), "files": files.iter().take(14).map(|file| json!({"n": file.name, "z": human_size(file.size as f64)})).collect::<Vec<_>>(),
            "projects": possible.iter().map(|one| json!({"n": one.repo, "x": one.about, "s": one.stars})).collect::<Vec<_>>(), "browser": browser, "why": why,
            "from": if page.on_github() { format!("github.com/{}", page.repo) } else { page.links.keys().next().cloned().unwrap_or_default() }, "z": page.size,
            "checked": !files.is_empty() && files.iter().all(|file| !file.digest.is_empty()),
        }))
    }

    /// What `look_up` found, or finds now.
    pub(super) fn known(&self, key: &str) -> Result<Looked> {
        let known = self.shop.looked.lock().get(key).cloned();
        known.map_or_else(|| self.look(key, ""), Ok)
    }

    // ------------------------------------------------------------ new versions of mods
    fn look_for_updates(self: &Arc<Self>, quiet: bool) -> Result<()> {
        let (mods, mut pages) = (self.manager.mods()?, HashMap::new());
        let listed: HashSet<&str> = mods.values().map(|one| one.origin("url")).filter(|url| !url.is_empty()).collect();
        for entry in self.shop.entries.read().clone().values() {
            for address in entry.links.values().filter(|link| listed.contains(link.as_str())) {
                let Ok(page) = self.shop.catalog.details(entry) else { continue };
                pages.insert(address.clone(), nyxara_manager::library::Shown { notes: page.changes().into(), version: page.version, date: page.updated, size: page.size });
            }
        }
        let found = self.manager.check_mod_updates(&pages)?;
        let fresh: Vec<String> = found.iter().filter(|one| one.update && !one.pinned).map(|one| one.id.clone()).collect();
        *self.mod_updates.lock() = found.into_iter().map(|one| (one.id.clone(), one)).collect();
        self.push();
        if quiet && self.chosen("upd") == "Automatic" {
            for id in &fresh {
                // with more files, only the user knows which one fits
                let one = self.mod_updates.lock().get(id).and_then(|one| one.release.as_ref()).is_some_and(|release| release.files.len() == 1);
                if one { self.update_mod(id.clone(), None)?; }
            }
        } else if quiet {
            let mut told = self.shop.told.lock();
            let new = fresh.iter().filter(|id| told.insert(id.to_string())).count();
            if new > 0 {                                 // the same update is announced once
                let names: Vec<&str> = fresh.iter().filter_map(|id| mods.get(id)).map(|one| one.name.as_str()).collect();
                let more = if names.len() > 3 { " and more" } else { "" };
                self.toast(&format!("{} ready", nyxara_manager::app::several(fresh.len(), "mod update")), &(names[..names.len().min(3)].join(", ") + more), "ok");
            }
        }
        Ok(())
    }

    /// Looks for new versions as soon as the lists of the sites are here, and again every few hours while Nyxara is open.
    pub(super) fn track(self: &Arc<Self>) {
        let mut first = true;
        while !self.is_closing() {
            if self.chosen("upd") != "Never" {
                if !std::mem::take(&mut first) { self.warm_shop(true); }         // what the sites list by now
                if let Err(error) = self.look_for_updates(true) { self.manager.warn(&format!("New versions could not be looked up: {error}")); }
            }
            if self.rest.wait(TRACK_EVERY) { return; }
        }
    }

    pub fn check_mods(self: &Arc<Self>) -> Result<Value> {
        self.look_for_updates(false)?;
        let (updates, mods) = (self.mod_updates.lock().clone(), self.manager.mods()?);
        let failed: Vec<&String> = updates.iter().filter(|(_, one)| !one.error.is_empty()).filter_map(|(id, _)| mods.get(id)).map(|one| &one.name).collect();
        Ok(json!({"n": updates.values().filter(|one| one.update && !one.pinned).count(), "failed": failed}))
    }

    /// The newest version of one mod.
    pub fn check_mod(self: &Arc<Self>, mid: String) -> Result<Value> {
        if !self.mod_updates.lock().contains_key(&mid) { self.look_for_updates(false)?; }
        let (found, one) = (self.mod_updates.lock().get(&mid).cloned().unwrap_or_default(), self.manager.get_mod(&mid)?);
        if found.latest.is_empty() {
            return Ok(json!({"latest": "", "update": false, "why": found.error}));
        }
        let files = found.release.map(|release| release.files).unwrap_or_default();
        Ok(json!({"latest": found.latest.trim_start_matches(['v', 'V']), "update": found.update, "notes": found.notes.chars().take(2500).collect::<String>(), "n": one.name,
                  "files": files.iter().take(14).map(|file| json!({"n": file.name, "z": human_size(file.size as f64)})).collect::<Vec<_>>(), "why": ""}))
    }

    /// Whether the user chose this file themselves, in a dialog or by dropping it.
    pub(super) fn is_dropped(&self, path: &Path) -> Result<()> {
        if !self.shop.dropped.lock().contains(path) {
            bail!("Choose that file again.");
        }
        Ok(())
    }
}
