//! Installing: a queue of mods that are downloaded, unpacked, checked and switched on.

use indexmap::IndexSet;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{App, ANY_FILE};
use nyxara_manager::catalog::mod_key;
use nyxara_manager::disk;
use nyxara_manager::downloads::{self, Asset, Cancelled, NeedsBrowser, Watch, ARCHIVES};
use nyxara_manager::ingestion::{self, ArchivePackage, NeedsChoice, Request};
use nyxara_manager::library::repo_of;
use nyxara_manager::records::Mod;
use nyxara_manager::util::{human_size, slug};
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Files with these verdicts are put into the game without asking.
const FINE: [&str; 4] = ["Verified", "Unverified Script", "Unverified Binary", "Data"];
const WATCH_TIME: Duration = Duration::from_secs(20 * 60);
const WATCH_STEP: Duration = Duration::from_millis(1500);
/// How far an install is at each step, of 1.
const STEPS: [(&str, f64); 4] = [("read", 0.72), ("check", 0.76), ("copy", 0.82), ("order", 0.95)];
const CLOSED: &str = "This mod changes files inside the game's archives. Choose your game folder first, then";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Step {
    #[default]
    Queued,
    Download,
    /// The user's own browser gets the file.
    Browser,
    /// It got a file whose name says nothing.
    Ask,
    /// The archive holds several versions.
    Choice,
    Install,
}

impl Step {
    fn name(self) -> &'static str {
        ["queued", "download", "browser", "ask", "choice", "install"][self as usize]
    }

    fn waits(self) -> bool {
        matches!(self, Step::Queued | Step::Browser | Step::Ask | Step::Choice)
    }
}

#[derive(Clone, Debug, Default)]
struct Now {
    step: Step,
    path: Option<PathBuf>,
    /// Where a mod site hands the file out.
    link: String,
    choice: Option<Vec<String>>,
    options: Vec<String>,
    single: bool,
    share: f64,
    note: String,
}

#[derive(Default)]
pub(super) struct Job {
    number: u64,
    title: String,
    /// The entry in Browse.
    key: String,
    /// What to download. Nothing when the file is on this computer already, or comes from a mod site.
    file: Option<Asset>,
    origin: Map<String, Value>,
    /// The installed mod that this replaces.
    keep_id: String,
    /// As the page says it.
    size: String,
    skip: Vec<String>,
    /// Also switch it on there, for a profile that came as a code.
    profile: String,
    now: Mutex<Now>,
    stop: AtomicBool,
}

impl Job {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn row(&self) -> Value {
        let now = self.now.lock();
        let web = self.file.is_some() || !now.link.is_empty() || matches!(now.step, Step::Browser | Step::Ask);
        json!({"id": self.number, "key": self.key, "n": self.title, "state": now.step.name(), "p": (now.share * 1000.0).round() / 10.0, "x": now.note, "web": web,
               "file": now.path.as_ref().filter(|_| now.step == Step::Ask).map(disk::name).unwrap_or_default(), "options": now.options, "single": now.single, "mid": self.keep_id})
    }

    /// Whether a file that arrived is this mod, as far as its name or size tells.
    fn is(&self, path: &Path, size: u64) -> bool {
        let name: String = disk::stem(path).to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
        mod_key(&self.title).iter().any(|word| word.len() > 3 && name.contains(word.as_str())) || !self.size.is_empty() && human_size(size as f64) == self.size
    }
}

impl App {
    fn next_number(&self) -> u64 {
        self.shop.numbers.fetch_add(1, Ordering::Relaxed)
    }

    /// Download a file of a release and install it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_file(self: &Arc<Self>, title: &str, key: &str, file: Asset, about: Value, version: &str, keep_id: &str, profile: &str) -> Result<u64> {
        let mut origin = about.as_object().cloned().unwrap_or_default();
        origin.insert("version".into(), version.trim_start_matches(['v', 'V']).into());
        origin.insert("tag".into(), version.into());
        Ok(self.queue(Job { number: self.next_number(), title: title.into(), key: key.into(), file: Some(file), origin, keep_id: keep_id.into(), profile: profile.into(), ..Job::default() }))
    }

    /// Download and install a mod from the list, after `look_up`.
    pub fn get(self: &Arc<Self>, key: String, number: Option<usize>) -> Result<u64> {
        let known = self.known(&key)?;
        if let Some(job) = self.shop.jobs.lock().iter().find(|job| job.key == key) {
            return Ok(job.number);
        }
        let keep = self.have(&self.manager.mods()?).get(&key).and_then(Value::as_str).unwrap_or("").to_string();
        let (page, about) = (&known.page, self.origin(&known.page));
        if let Some(file) = known.files.get(number.unwrap_or(0)).or(known.files.first()) {
            return self.get_file(&page.title, &key, file.clone(), about, &known.release.map(|release| release.version).unwrap_or_default(), &keep, "");
        }
        if page.download.is_empty() || page.on_github() {
            bail!("{} could not be fetched. Its page does not say where the file is.", page.title);
        }
        // One file, because the user pressed Install: Nyxara's own browser gets it, as the user's browser would.
        let now = Now { link: page.download.clone(), ..Now::default() };
        Ok(self.queue(Job { number: self.next_number(), title: page.title.clone(), key, origin: about.as_object().cloned().unwrap_or_default(), keep_id: keep, size: page.size.clone(), now: Mutex::new(now), ..Job::default() }))
    }

    /// A file that mods depend on, straight from the project that makes it.
    pub(super) fn get_release(self: &Arc<Self>, title: &str, repo: &str, wanted: &Regex) -> Result<()> {
        let found = downloads::releases(repo)?;
        let release = downloads::newest(&found).cloned().unwrap_or_default();
        let file = release.files.iter().find(|file| wanted.is_match(&file.name)).ok_or_else(|| anyhow!("{title} has no file for this on GitHub at the moment."))?;
        let about = json!({"title": title, "author": repo.split('/').next(), "url": format!("https://github.com/{repo}"), "repo": repo});
        self.get_file(title, &format!("{repo} {title}"), file.clone(), about, &release.version, "", "").map(|_| ())
    }

    pub fn update_mod(self: &Arc<Self>, mid: String, number: Option<usize>) -> Result<u64> {
        let (update, one) = (self.mod_updates.lock().get(&mid).cloned().ok_or_else(|| anyhow!("Check for updates first."))?, self.manager.get_mod(&mid)?);
        if let Some(release) = update.release {
            if let Some(file) = release.files.get(number.unwrap_or(0)).or(release.files.first()) {
                let mut about = one.origin.clone();
                if one.origin("title").is_empty() { about.insert("title".into(), one.name.clone().into()); }
                about.insert("repo".into(), repo_of(&one).into());
                return self.get_file(&one.name, "", file.clone(), Value::Object(about), &release.version, &mid, "");
            }
        }
        if let Some(key) = self.key_of_page(one.origin("url")) {
            self.look(&key, "")?;
            return self.get(key, None);
        }
        self.open_page(mid)?;
        Ok(0)
    }

    // ------------------------------------------------------------ files on this computer
    pub fn pick_files(self: &Arc<Self>) -> Result<Vec<PathBuf>> {
        let kinds = [("Mod archives", &["zip", "7z", "rar"][..]), ANY_FILE[0]];
        let files = self.host.files("Add mods", &kinds, true);
        self.shop.dropped.lock().extend(files.iter().cloned());
        Ok(files)
    }

    /// Files that were dropped on the window, with their real paths.
    pub fn files_dropped(&self, files: Vec<PathBuf>) {
        self.shop.dropped.lock().extend(files.iter().cloned());
        self.tell("drag", json!({"on": false}));
        if !files.is_empty() {
            self.tell("dropped", files.iter().map(|path| json!({"path": path, "dir": path.is_dir()})).collect());
        }
    }

    pub fn files_above(&self, on: bool) {
        self.tell("drag", json!({"on": on}));
    }

    /// A single plugin or script is put in a folder of its own, like an archive with one file.
    fn unpacked(&self, source: &Path) -> Result<PathBuf> {
        if source.is_dir() || ARCHIVES.contains(&disk::ending(source).as_str()) {
            return Ok(source.into());
        }
        let stem = disk::stem(source);
        let holder = self.manager.paths.tmp().join("single").join(slug(&stem));
        disk::remove_tree(&holder)?;
        let folder = holder.join(&stem);
        disk::make_dir(&folder)?;
        disk::copy(source, folder.join(disk::name(source)))?;
        Ok(folder)
    }

    fn package_fits(&self, then: &str) -> Result<()> {
        if !self.manager.game_ready() {
            bail!("{CLOSED} {then} it again.");
        }
        Ok(())
    }

    /// What is in a file, before anything is installed.
    pub fn inspect(self: &Arc<Self>, path: String, choice: Option<Vec<String>>) -> Result<Value> {
        let source = Path::new(&path);
        self.is_dropped(source)?;
        let mm = &self.manager;
        let mut result = json!({"path": path, "n": if source.is_file() { disk::stem(source) } else { disk::name(source) }});
        let place = self.unpacked(source)?;
        let opened = match ingestion::open(&Request { choice, ..Request::new(&place) }, &mm.paths, &mm.settings(), &Default::default(), Some(&mm.adapter()?)) {
            Ok(opened) => opened,
            Err(error) if error.is::<ArchivePackage>() => {
                self.package_fits("add")?;
                (result["package"], result["z"]) = (true.into(), disk::size(source).unwrap_or(0).into());
                return Ok(result);
            }
            Err(error) => {
                let need = error.downcast::<NeedsChoice>()?;
                (result["options"], result["single"]) = (json!(need.options), need.single.into());
                return Ok(result);
            }
        };
        let mods = mm.mods()?;
        let (hidden, about) = (self.trash(&mods), &opened.about);
        let active: IndexSet<String> = mm.active_profile()?.mods.into_iter().filter(|entry| entry.enabled && !hidden.contains(&entry.id)).map(|entry| entry.id).collect();
        // of several mods with the same file the last one wins, so that one is named
        let owners: HashMap<String, &String> = active.iter().filter(|id| **id != about.id).filter_map(|id| mods.get(id)).flat_map(|one| one.files.keys().map(|rel| (rel.to_lowercase(), &one.name))).collect();
        let files: Vec<Value> = opened.map.deploy.iter().map(|(rel, from)| json!({
            "n": rel, "z": opened.size(from), "k": ingestion::classify(rel), "own": owners.get(&rel.to_lowercase()).copied().cloned().unwrap_or_default(),
        })).collect();
        let more = json!({"id": about.id, "n": about.name, "v": about.version, "by": about.author, "d": about.description, "docs": opened.map.docs, "old": mods.get(&about.id).map(|one| one.version.clone()).unwrap_or_default(),
                          "need": about.requires.iter().filter(|need| !active.contains(&need.id)).map(|need| &need.id).collect::<Vec<_>>(), "files": files});
        if let (Some(result), Value::Object(more)) = (result.as_object_mut(), more) { result.extend(more); }
        Ok(result)
    }

    pub fn install_file(self: &Arc<Self>, path: String, skip: Option<Vec<String>>, choice: Option<Vec<String>>) -> Result<u64> {
        let source = PathBuf::from(path);
        self.is_dropped(&source)?;
        let title = if source.is_file() { disk::stem(&source) } else { disk::name(&source) };
        let now = Now { path: Some(source), choice, ..Now::default() };
        Ok(self.queue(Job { number: self.next_number(), title, skip: skip.unwrap_or_default(), now: Mutex::new(now), ..Job::default() }))
    }

    // ------------------------------------------------------------ the queue
    pub(super) fn job_rows(&self) -> Vec<Value> {
        self.shop.jobs.lock().iter().map(|job| job.row()).collect()
    }

    fn tell_job(&self, job: &Job) {
        self.tell("job", job.row());
    }

    fn queue(self: &Arc<Self>, job: Job) -> u64 {
        let job = Arc::new(job);
        self.shop.jobs.lock().push(job.clone());
        self.tell_job(&job);
        self.next_job();
        job.number
    }

    fn drop_job(&self, job: &Job) {
        self.shop.jobs.lock().retain(|one| one.number != job.number);
        self.tell("job", json!({"id": job.number, "state": "gone"}));
        let _ = disk::remove_tree(self.box_of(job));
    }

    fn box_of(&self, job: &Job) -> PathBuf {
        self.manager.paths.tmp().join("downloads").join(job.number.to_string())
    }

    /// Start what waits, as many at once as Settings allows.
    fn next_job(self: &Arc<Self>) {
        let most: usize = self.chosen("dls").parse().unwrap_or(3);
        let ready: Vec<Arc<Job>> = {
            let jobs = self.shop.jobs.lock();
            let busy = jobs.iter().filter(|job| matches!(job.now.lock().step, Step::Download | Step::Install)).count();
            jobs.iter().filter(|job| job.now.lock().step == Step::Queued).take(most.saturating_sub(busy)).map(|job| {
                let mut now = job.now.lock();
                now.step = if (job.file.is_some() || !now.link.is_empty()) && now.path.is_none() { Step::Download } else { Step::Install };
                job.clone()
            }).collect()
        };
        for job in ready {
            self.beside(move |app| { app.work(&job); Ok(()) });
        }
    }

    /// The highest speed of one download, in bytes a second. 0: as fast as it can.
    fn limit(&self) -> f64 {
        let most = self.chosen("cap").split(' ').next().and_then(|text| text.parse::<f64>().ok()).unwrap_or(0.0);
        let at_once = self.shop.jobs.lock().iter().filter(|job| job.now.lock().step == Step::Download).count().max(1);
        most * 1024.0 * 1024.0 / at_once as f64
    }

    fn work(self: &Arc<Self>, job: &Arc<Job>) {
        let outcome = self.fetch(job).and_then(|path| {
            { let mut now = job.now.lock(); (now.step, now.path) = (Step::Install, Some(path.clone())); now.note.clear(); }
            self.put_in(job, &path)
        });
        if let Err(error) = outcome {
            let mut now = job.now.lock();
            if error.is::<Cancelled>() || job.stopped() || self.is_closing() {
                drop(now);
                self.drop_job(job);
            } else if error.is::<NeedsBrowser>() {
                let link = std::mem::take(&mut now.link);
                *now = Now { step: Step::Browser, choice: now.choice.take(), ..Now::default() };
                drop(now);
                self.use_browser(job, link);
            } else if let Some(need) = error.downcast_ref::<NeedsChoice>() {
                let usual: Vec<&String> = need.options.iter().filter(|name| pattern!(r"(?i)(?:^|[^a-z])(default|standard|normal|recommended|main)(?:$|[^a-z])").is_match(name)).collect();
                if let ([one], true, None) = (&usual[..], need.single, &now.choice) {
                    (now.choice, now.step) = (Some(vec![one.to_string()]), Step::Queued);       // the version that the author calls the normal one
                } else {
                    (now.step, now.options, now.single) = (Step::Choice, need.options.clone(), need.single);
                    drop(now);
                    self.tell_job(job);
                }
            } else {
                drop(now);
                self.drop_job(job);
                let text = error.to_string().lines().next().unwrap_or("").to_string();
                self.manager.error(&format!("{}: {text}", job.title));
                self.tell("failed", json!({"id": job.number, "key": job.key, "n": job.title, "x": text}));
            }
        }
        self.next_job();
    }

    /// The file of a job, downloaded if it has to be.
    fn fetch(&self, job: &Job) -> Result<PathBuf> {
        let (path, link) = { let now = job.now.lock(); (now.path.clone(), now.link.clone()) };
        if let Some(path) = path {
            return Ok(path);
        }
        self.tell_job(job);
        let progress = |done: u64, total: u64, speed: f64| {
            {
                let mut now = job.now.lock();
                now.share = if total > 0 { 0.7 * done as f64 / total as f64 } else { 0.0 };
                now.note = human_size(done as f64);
                if total > 0 { now.note += &format!(" of {}", human_size(total as f64)); }
                if speed > 0.0 { now.note += &format!(", {}/s", human_size(speed)); }
            }
            self.tell_job(job);
        };
        let (folder, stopped) = (self.box_of(job), || job.stopped() || self.is_closing());
        let path = match &job.file {
            Some(file) => downloads::fetch(file, &folder, &Watch { progress: &progress, stopped: &stopped, limit: &|| self.limit() })?,
            None => self.host.fetch(&link, &folder, &progress, &stopped)?,
        };
        if self.is_on("arch") {
            let kept = self.manager.paths.root.join("downloads");
            disk::make_dir(&kept)?;
            disk::copy(&path, kept.join(disk::name(&path)))?;
        }
        Ok(path)
    }

    fn put_in(self: &Arc<Self>, job: &Job, path: &Path) -> Result<()> {
        let mm = &self.manager;
        let step = |name: &str| {
            { let mut now = job.now.lock(); now.share = STEPS.iter().find(|(step, _)| *step == name).map_or(now.share, |(_, share)| *share); now.note.clear(); }
            self.tell_job(job);
        };
        if job.stopped() {
            return Err(Cancelled.into());
        }
        let (place, choice) = (self.unpacked(path)?, job.now.lock().choice.clone());
        let ask = Request { source: &place, origin: job.origin.clone(), cover: self.cover_of(&job.key), keep_id: &job.keep_id, choice, skip: job.skip.clone(), tell: &step };
        let one = match mm.add_mod(ask) {
            Err(error) if error.is::<ArchivePackage>() => {
                self.package_fits("install")?;
                let warnings = mm.install_archive_package(path)?;
                self.drop_job(job);
                self.tell("done", json!({"id": job.number, "key": job.key, "n": job.title, "package": true, "x": warnings.first().cloned().unwrap_or_default()}));
                return Ok(());
            }
            one => one?,
        };
        if !job.profile.is_empty() {
            let _only = mm.alone();
            let mut profile = mm.profiles.load_with(&job.profile, &mm.mods()?)?;
            profile.set_enabled(&one.id, true);
            mm.profiles.save(&profile)?;
        }
        self.drop_job(job);
        self.installed(one, Some(job))
    }

    /// Switch a new mod on, and put it into the game when that is what the user wants.
    pub(super) fn installed(self: &Arc<Self>, one: Mod, job: Option<&Job>) -> Result<()> {
        let (mm, id, fresh) = (&self.manager, one.id.clone(), one.previous.is_none());
        let shared = job.is_some_and(|job| !job.profile.is_empty());
        self.beside(|app| { app.match_mods(); Ok(()) });
        let (on, clashes) = {
            let _only = mm.alone();
            self.out_of_trash(&id)?;
            if fresh && !shared {
                mm.set_enabled(&id, true)?;
                if self.is_on("sort") { mm.auto_sort()?; }
            }
            self.mod_updates.lock().shift_remove(&id);
            mm.forget_update_mark(&id)?;
            let on = mm.active_profile()?.mods.iter().any(|entry| entry.id == id && entry.enabled);
            (on, if self.is_on("chk") { mm.resolve()?.conflicts.values().filter(|ids| ids.contains(&id)).count() } else { 0 })
        };
        self.push();
        let risky: Vec<Value> = one.files.iter().filter(|(_, file)| !FINE.contains(&file.risk.as_str())).take(12)
            .map(|(rel, file)| json!({"n": rel, "w": if file.risk_details.is_empty() { &file.risk } else { &file.risk_details }})).collect();
        let place = mm.settings().auto_install && on && mm.can_place() && self.session.lock().is_none() && !shared;
        self.tell("done", json!({"id": job.map_or(0, |job| job.number), "key": job.map_or("", |job| &job.key), "mid": id, "n": one.name, "v": one.version, "new": fresh, "on": on,
                                 "place": place && risky.is_empty(), "risky": if place { &risky[..] } else { &[] }, "clash": clashes}));
        if place && risky.is_empty() { self.place(id)?; }
        Ok(())
    }

    /// Put the mods that are on into the game, and check that this one is there.
    pub fn place(self: &Arc<Self>, mid: String) -> Result<()> {
        let (mm, name) = (&self.manager, self.manager.get_mod(&mid)?.name);
        let (waiting, states) = {
            let _only = mm.alone();
            self.busy("deploy", true);
            let done = (|| {
                let waiting = mm.install_into_game()?;
                self.empty_trash()?;
                Ok::<_, nyxara_core::error::Error>((waiting, mm.check_ready(true)?))
            })();
            self.busy("deploy", false);
            done?
        };
        self.push();
        let good = |id: &str| states.get(id).is_some_and(|state| state.level == "ok");
        let bad = states.get(&mid).filter(|state| state.level != "ok");
        let waits = bad.filter(|_| waiting.is_empty()).map(|state| self.get_what_is_missing(&mid, state.fix)).unwrap_or_default();
        let there: Vec<String> = self.shop.lacking.lock().extract_if(|id| good(id)).collect();        // what these waited for is there now
        for other in there.into_iter().filter(|id| *id != mid) {
            if let Ok(one) = mm.get_mod(&other) { self.tell("placed", json!({"mid": other, "n": one.name, "ok": true, "at": self.places(&other), "x": "", "fix": ""})); }
        }
        let why = if waiting.is_empty() { bad.map(|state| format!("{}. {}", state.short, state.long)).unwrap_or_default() } else { waiting.clone() };
        self.tell("placed", json!({"mid": mid, "n": name, "ok": waiting.is_empty() && bad.is_none(), "at": self.places(&mid), "waits": waits, "x": why, "fix": bad.map_or("", |state| state.fix)}));
        Ok(())
    }

    /// The folders that the files of a mod are in.
    fn places(&self, id: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for entry in self.manager.state.journal().unwrap_or_default().iter().filter(|entry| entry.mod_id == id) {
            let folder = self.manager.place(&entry.rel).ok().and_then(|path| path.parent().map(Path::to_path_buf));
            if let Some(folder) = folder.filter(|folder| !found.contains(folder)) { found.push(folder); }
        }
        found.truncate(4);
        found
    }

    /// Most plugins need ViceHook. It comes from its own project on GitHub, like any mod from the list, without a question. Returns the
    /// name of what is on its way. Each thing is fetched once; if that did not help, the user is told.
    fn get_what_is_missing(self: &Arc<Self>, id: &str, what: &str) -> String {
        let Some((_, name)) = [("hook", "ViceHook"), ("vise", "VISE"), ("starter", "ViceHook loader")].into_iter().find(|(key, _)| *key == what) else { return String::new() };
        if self.shop.jobs.lock().iter().any(|job| job.title == name) {           // another mod asked for it a moment ago
            self.shop.lacking.lock().insert(id.into());
            return name.into();
        }
        if !self.shop.fetched.lock().insert(what.into()) {
            return String::new();
        }
        self.shop.lacking.lock().insert(id.into());
        if let Err(error) = self.fix(what.into()) {
            self.shop.lacking.lock().remove(id);
            self.shop.fetched.lock().remove(what);       // no connection: the next mod may try again
            self.manager.warn(&format!("{name} could not be fetched: {error}"));
            return String::new();
        }
        name.into()
    }

    fn job(&self, number: u64) -> Option<Arc<Job>> {
        self.shop.jobs.lock().iter().find(|job| job.number == number).cloned()
    }

    pub fn stop_job(self: &Arc<Self>, number: u64) -> Result<bool> {
        let Some(job) = self.job(number) else { return Ok(false) };
        job.stop.store(true, Ordering::Relaxed);
        if job.now.lock().step.waits() { self.drop_job(&job); }
        Ok(true)
    }

    pub(super) fn stop_jobs(&self) {
        for job in self.shop.jobs.lock().iter() { job.stop.store(true, Ordering::Relaxed); }
    }

    pub fn choose(self: &Arc<Self>, number: u64, choice: Vec<String>) -> Result<()> {
        if let Some(job) = self.job(number) {
            {
                let mut now = job.now.lock();
                if now.step != Step::Choice || choice.is_empty() || !choice.iter().all(|one| now.options.contains(one)) { return Ok(()); }
                (now.choice, now.step) = (Some(choice), Step::Queued);
            }
            self.next_job();
        }
        Ok(())
    }

    // ------------------------------------------------------------ files that the user's browser gets
    /// The browser got a file whose name says nothing. Only the user knows whether it is the mod.
    pub fn accept_file(self: &Arc<Self>, number: u64, yes: bool) -> Result<()> {
        let Some(job) = self.job(number).filter(|job| job.now.lock().step == Step::Ask) else { return Ok(()) };
        if yes {
            job.now.lock().step = Step::Queued;
            self.next_job();
        } else {
            { let mut now = job.now.lock(); (now.path, now.step) = (None, Step::Browser); }
            self.tell_job(&job);
            self.watch();
        }
        Ok(())
    }

    fn use_browser(self: &Arc<Self>, job: &Arc<Job>, link: String) {
        // one download of the browser is watched at a time, or a file could end up at the wrong mod
        let old: Vec<Arc<Job>> = self.shop.jobs.lock().iter().filter(|one| one.number != job.number && matches!(one.now.lock().step, Step::Browser | Step::Ask)).cloned().collect();
        old.iter().for_each(|one| self.drop_job(one));
        *self.shop.seen.lock() = self.arrived();
        self.tell_job(job);
        if let Err(error) = self.open_link(link) { self.manager.warn(&error.to_string()); }
        self.watch();
    }

    /// The archives in the folder that the browser saves to.
    fn arrived(&self) -> HashMap<PathBuf, (u64, i64)> {
        let files = disk::list(self.downloads_folder()).unwrap_or_default().into_iter().filter(|path| ARCHIVES.contains(&disk::ending(path).as_str()));
        files.filter_map(|path| { let about = disk::about(&path).ok().filter(|about| about.is_file())?; Some((path, (about.len(), disk::changed(&about)))) }).collect()
    }

    fn watch(self: &Arc<Self>) {
        if self.shop.watching.swap(true, Ordering::AcqRel) { return; }
        self.beside(|app| {
            let (end, mut growing) = (Instant::now() + WATCH_TIME, HashMap::new());
            let waiting = || app.shop.jobs.lock().iter().find(|job| job.now.lock().step == Step::Browser).cloned();
            while let Some(job) = waiting() {
                if Instant::now() > end { app.drop_job(&job); }
                if app.is_closing() || app.has_arrived(&job, &mut growing) || app.rest.wait(WATCH_STEP) { break; }
            }
            app.shop.watching.store(false, Ordering::Release);
            Ok(())
        });
    }

    /// True when a new file is there, whether or not it is certain that it is the mod.
    fn has_arrived(self: &Arc<Self>, job: &Arc<Job>, growing: &mut HashMap<PathBuf, (u64, i64)>) -> bool {
        for (path, state) in self.arrived() {
            if self.shop.seen.lock().get(&path) == Some(&state) { continue; }
            // still arriving: wait until it stops growing
            if state.0 == 0 || growing.insert(path.clone(), state) != Some(state) { continue; }
            self.shop.seen.lock().insert(path.clone(), state);
            let right = job.is(&path, state.0);
            { let mut now = job.now.lock(); (now.path, now.step) = (Some(path), if right { Step::Queued } else { Step::Ask }); }
            if right { self.next_job(); } else { self.tell_job(job); }
            return true;
        }
        false
    }
}
