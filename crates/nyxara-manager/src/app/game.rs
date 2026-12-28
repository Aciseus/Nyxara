//! The game: starting it, checking its files, copies of its program, logs, and new versions of Nyxara itself.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{keep, shown::sentence, App};
use nyxara_manager::config::{resource_dir, VERSION};
use nyxara_manager::manifest::cmp_version;
use nyxara_manager::resolver::Level;
use nyxara_manager::session::{End, NoRunner, QUICK};
use nyxara_manager::{net, updates, util, windows};
use serde_json::{json, Value};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const RUNTIME: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
const DISCORD: &str = "https://discord.gg/f9JUJtbqaJ";
const FIRST_OUT: &str = "Take your mods out of the game first";

impl App {
    /// The first thing the page asks for.
    pub fn start(self: &Arc<Self>) -> Result<Value> {
        self.awake.set();
        let filters: serde_json::Map<String, Value> = nyxara_manager::filters::FILTERS.iter().map(|(name, choices)| (name.to_string(), json!(choices.iter().map(|(choice, _)| choice).collect::<Vec<_>>()))).collect();
        Ok(json!({"state": self.state()?, "shop": self.shop_rows(), "log": {"activity": *self.activity.lock(), "loader": *self.loader.lock()}, "filters": filters,
                  "links": {"discord": DISCORD, "github": updates::PAGE}, "windows": cfg!(windows)}))
    }

    // ------------------------------------------------------------ the files of the game
    fn checked(&self, broken: usize) -> Result<()> {
        self.manager.state.set_note("checked", &util::seconds_now())?;
        self.manager.state.set_note("broken", &broken)
    }

    /// Compare every file with the clean copy that was recorded. The first time there is only something to record.
    pub fn check_game(self: &Arc<Self>) -> Result<Value> {
        let mm = &self.manager;
        let result = {
            let _only = mm.alone();
            if !mm.game_ready() {
                bail!("Choose your game folder first.");
            }
            if mm.state.baseline()?.is_empty() {
                if !mm.state.journal()?.is_empty() {
                    bail!("{FIRST_OUT}, so Nyxara can note what the clean game looks like. Use Take mods out of the game on the Mods page.");
                }
                let count = mm.baseline()?;
                self.checked(0)?;
                json!({"first": true, "n": count})
            } else {
                let wrong = mm.verify()?;
                self.checked(wrong.len())?;
                json!({"first": false, "n": wrong.len(), "rows": wrong.iter().take(200).map(|(rel, why)| json!({"n": rel, "w": why})).collect::<Vec<_>>()})
            }
        };
        self.push();
        Ok(result)
    }

    /// The game was updated or changed on purpose: this is the clean state from now on.
    pub fn record_game(self: &Arc<Self>) -> Result<usize> {
        let count = {
            let _only = self.manager.alone();
            if !self.manager.state.journal()?.is_empty() {
                bail!("{FIRST_OUT}. Use Take mods out of the game on the Mods page.");
            }
            let count = self.manager.baseline()?;
            self.checked(0)?;
            count
        };
        self.push();
        Ok(count)
    }

    pub fn backup_now(self: &Arc<Self>) -> Result<bool> {
        let made = {
            let _only = self.manager.alone();
            self.manager.backup_exe()?
        };
        self.push();
        Ok(made)
    }

    pub fn restore_backup(self: &Arc<Self>, digest: String) -> Result<()> {
        self.game_is_closed()?;
        {
            let _only = self.manager.alone();
            self.manager.restore_exe(&digest)?;
        }
        self.push();
        Ok(())
    }

    pub fn delete_backup(self: &Arc<Self>, digest: String) -> Result<()> {
        {
            let _only = self.manager.alone();
            self.manager.vault().forget(&digest)?;
        }
        self.push();
        Ok(())
    }

    pub fn cache_size(self: &Arc<Self>) -> Result<u64> {
        Ok(self.manager.runner_cache_size().unwrap_or(0))        // this launcher keeps no cache, or there is no game folder yet
    }

    pub fn clear_cache(self: &Arc<Self>) -> Result<u64> {
        self.manager.clear_runner_cache()
    }

    // ------------------------------------------------------------ playing
    pub(super) fn game_is_closed(&self) -> Result<()> {
        if self.session.lock().is_some() {
            bail!("Close the game first.");
        }
        Ok(())
    }

    /// Start the game. Anything that has to be decided first comes back instead.
    pub fn launch(self: &Arc<Self>, clean: bool, anyway: Option<bool>) -> Result<Value> {
        let mm = &self.manager;
        if self.session.lock().is_some() || self.starting.load(Ordering::Relaxed) {
            return Ok(json!({}));
        }
        if !mm.game_ready() {
            return Ok(json!({"need": "game"}));
        }
        if !mm.find_runner()? {
            return Ok(json!({"need": "runner"}));
        }
        if !clean && !anyway.unwrap_or(false) {
            let _only = mm.alone();
            mm.mods_back()?;
            let mut issues = mm.preflight()?;
            issues.retain(|issue| matches!(issue.level, Level::Error | Level::Warn) && !["no-baseline", "not-deployed"].contains(&issue.code));
            if !issues.is_empty() {
                let mods = mm.mods()?;
                return Ok(json!({"need": "check", "stop": issues.iter().any(|issue| issue.level == Level::Error), "rows": issues.iter().take(8).map(|issue| sentence(issue, &mods)).collect::<Vec<_>>()}));
            }
        }
        if self.starting.swap(true, Ordering::AcqRel) {
            return Ok(json!({}));
        }
        self.push();
        let started = {
            let _only = mm.alone();
            self.loader.lock().clear();
            self.tell("log", json!({"list": "loader", "lines": [], "clear": true}));
            let (hears, ends) = (Arc::downgrade(self), Arc::downgrade(self));
            let on_log = move |text: &str| if let Some(app) = hears.upgrade() { app.game_said(text); };
            let on_end = move |end: End| if let Some(app) = ends.upgrade() { app.game_closed(end); };
            let started = if clean { mm.launch_clean(on_log, on_end) } else { mm.launch(&[], on_log, on_end) };
            started.map(|session| {
                *self.session.lock() = Some(session.clone());
                if session.is_over() { *self.session.lock() = None; }        // it ended at once, and has said so already
            })
        };
        self.starting.store(false, Ordering::Release);
        self.push();
        match started {
            Err(error) if error.is::<NoRunner>() => return Ok(json!({"need": "runner"})),
            started => started?,
        }
        self.note_profile(&mm.settings().active_profile, "last", util::seconds_now().into())?;
        self.push();
        Ok(json!({"on": true, "n": if clean { 0 } else { mm.resolve()?.order.len() }}))
    }

    fn game_said(&self, text: &str) {
        let all: Vec<&str> = text.lines().collect();
        let lines: Vec<Value> = all[all.len().saturating_sub(400)..].iter().map(|line| {
            let kind = if pattern!(r"(?i)\b(error|fatal|exception|failed)\b").is_match(line) { "error" } else if pattern!(r"(?i)\bwarn").is_match(line) { "warn" } else { "info" };
            json!(["", kind, line])
        }).collect();
        keep(&self.loader, lines.iter().cloned());
        self.tell("log", json!({"list": "loader", "lines": lines}));
    }

    fn game_closed(self: &Arc<Self>, end: End) {
        *self.session.lock() = None;
        self.push();
        let hunting = self.manager.hunt().is_some();
        let mut about = json!({"code": end.code, "bisect": hunting});
        if !hunting && end.code != 0 && !end.stopped {
            let (seconds, quick) = (end.seconds.round().max(1.0) as usize, end.seconds < QUICK);
            let mut text = if quick { format!("The game closed after {} (code {}).", nyxara_manager::app::several(seconds, "second"), end.code) } else { format!("The game stopped with code {}.", end.code) };
            let suspect = if end.clean { String::new() } else { self.manager.last_loaded(&end.tail).unwrap_or_default() };
            if !suspect.is_empty() {
                text += &format!("\n\nThe last mod in its log is {suspect}. That is a hint, not proof.");
            } else if quick && end.clean {
                text += "\n\nNo mods were on, so the cause is the launcher or the game files. Try starting the launcher without Nyxara.";
            }
            for (key, value) in [("t", json!(if quick { "The game did not stay open" } else { "The game crashed" })), ("x", json!(text)), ("clean", json!(end.clean))] { about[key] = value; }
        }
        self.tell("closed", about);
    }

    pub fn stop_game(self: &Arc<Self>) -> Result<()> {
        let session = self.session.lock().clone();
        if let Some(session) = session { session.stop(); }
        Ok(())
    }

    // ------------------------------------------------------------ logs
    pub fn diagnose(self: &Arc<Self>) -> Result<Value> {
        let lines: Vec<String> = self.loader.lock().iter().filter_map(|line| line[2].as_str().map(str::to_string)).collect();
        let result = self.manager.diagnose(&lines)?;
        let suspect = match &result.culprit { Some(lead) => self.manager.state.get_mod(&lead.id)?.map(|one| one.name), None => None };
        Ok(json!({"events": result.events.iter().take(20).collect::<Vec<_>>(), "logs": result.logs.iter().map(|(name, lines)| json!({"n": name, "x": lines[lines.len().saturating_sub(400)..].join("\n")})).collect::<Vec<_>>(),
                  "suspect": suspect.unwrap_or_default(), "line": result.culprit.map(|lead| lead.line).unwrap_or_default()}))
    }

    /// Everything that helps to find a problem, in one zip. It stays on this computer.
    pub fn report(self: &Arc<Self>) -> Result<String> {
        let path = self.manager.diagnostics("manual", &[])?;
        self.host.open(&path.parent().unwrap_or(&path).to_string_lossy())?;
        Ok(nyxara_manager::disk::name(path))
    }

    pub fn clear_log(self: &Arc<Self>, which: String) -> Result<()> {
        if which == "loader" { &self.loader } else { &self.activity }.lock().clear();
        Ok(())
    }

    /// What Windows says about this computer, for the recommended settings. It is shown and then forgotten.
    pub fn computer(self: &Arc<Self>) -> Result<Value> {
        let whole = |bytes: u64| (bytes as f64 / (1u64 << 30) as f64).round() as u64;
        Ok(json!({"threads": std::thread::available_parallelism().map_or(0, usize::from), "memory": whole(windows::memory()), "video": whole(windows::video_memory())}))
    }

    // ------------------------------------------------------------ folders and links
    pub fn open_notices(self: &Arc<Self>) -> Result<()> {
        self.host.open(&resource_dir().join("THIRD_PARTY_NOTICES.txt").to_string_lossy())
    }

    pub fn open_folder(self: &Arc<Self>, which: String) -> Result<()> {
        let (paths, mine) = (&self.manager.paths, self.manager.settings());
        let place = match which.as_str() {
            "game" => mine.game(), "mods" => mine.mods(), "library" => Some(paths.staging()), "logs" => Some(paths.logs()), "reports" => Some(paths.diagnostics()),
            "data" => Some(paths.root.clone()), "launcher" => Some(self.now().l).filter(|folder| !folder.is_empty()).map(Into::into), "saves" => (!mine.saves_dir.is_empty()).then(|| mine.saves_dir.clone().into()),
            "away" => Some(paths.quarantine()), "downloads" => Some(self.downloads_folder()), _ => None,
        }.ok_or_else(|| anyhow!("That folder isn't set yet."))?;
        if !place.is_dir() {
            bail!("{} isn't there any more.", place.display());
        }
        self.host.open(&place.to_string_lossy())
    }

    /// Only web addresses, and only over https, go to the browser.
    pub fn open_link(self: &Arc<Self>, address: String) -> Result<()> {
        if !pattern!(r#"^https://[A-Za-z0-9.-]+(?:[:/?#][^\s"<>\\^`{|}\x00-\x1f]*)?$"#).is_match(&address) {
            bail!("This mod has no page.");
        }
        self.host.open(&address)
    }

    pub fn copy(self: &Arc<Self>, text: String) -> Result<()> {
        self.host.copy(&text.chars().take(200_000).collect::<String>())
    }

    pub fn window(self: &Arc<Self>, what: String, more: Option<Value>) -> Result<()> {
        let more = more.unwrap_or_default();
        self.host.window(&what, more.as_str().unwrap_or(""))
    }

    /// Get a mod to work that is in place but cannot start yet.
    pub fn fix(self: &Arc<Self>, what: String) -> Result<()> {
        match what.as_str() {
            "hook" => {
                let mods = self.manager.mods()?;
                if let Some(id) = mods.iter().find(|(_, one)| one.file_like("vicehook.dll").is_some()).map(|(id, _)| id.clone()) {
                    if self.manager.active_profile()?.mods.iter().any(|entry| entry.id == id && !entry.enabled) {
                        self.manager.set_enabled(&id, true)?;
                        return self.place(id);
                    }
                }
                self.get_release("ViceHook", nyxara_manager::ready::HOOK_REPO, pattern!(r"(?i)^vicehook-[\d.]+.*windows.*\.zip$"))
            }
            "vise" => self.get_release("VISE", nyxara_manager::ready::VISE_REPO, pattern!(r"(?i)^vise-runner-bundle-.*windows-x64\.zip$")),
            "starter" => self.get_release("ViceHook loader", nyxara_manager::ready::HOOK_REPO, pattern!(r"(?i)^vicehook-loader.*\.zip$")),
            "runner" => self.choose_runner().map(|_| ()),
            "runtime" => self.host.open(RUNTIME),
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------ new versions of Nyxara
    /// Ask GitHub for the newest version, and remember it if it is newer than this one. Returns what GitHub has.
    pub(super) fn look_for_release(&self) -> Result<String> {
        let found = if self.chosen("chan") == "Preview" {
            match updates::all() {
                Err(error) if updates::is_busy(&error) => updates::latest(),
                all => all.map(|all| all.into_iter().max_by(|one, two| cmp_version(&one.version, &two.version))),
            }
        } else { updates::latest() };
        let found = found.map_err(|error| match net::refused(&error) {
            Some(code) => anyhow!("GitHub answered {code}."),
            None => anyhow!("GitHub could not be reached. Check your connection and try again."),
        })?;
        let newest = found.as_ref().map(|found| found.version.clone()).unwrap_or_default();
        *self.release.lock() = found.filter(|found| cmp_version(&found.version, VERSION).is_gt());
        self.push();
        Ok(newest)
    }

    pub fn check_release(self: &Arc<Self>) -> Result<Value> {
        let newest = self.look_for_release()?;
        let newer = self.release.lock().clone().unwrap_or_default();
        Ok(json!({"newer": newer.version, "newest": newest, "notes": util::cut(&newer.notes, 3000), "can": self.host.program().is_some() && newer.program().is_some()}))
    }

    pub fn releases(self: &Arc<Self>) -> Result<Value> {
        let all = updates::all().map_err(|error| if updates::is_busy(&error) { anyhow!("GitHub is busy. Try again in a minute.") } else { error })?;
        let rows = all.iter().map(|one| json!({"v": one.version, "x": util::cut(&one.notes, 3000)})).collect();
        *self.releases.lock() = all;
        Ok(rows)
    }

    /// Get the new Nyxara.exe, compare it with its checksum, and use it from the next start on, which is right away. What Nyxara cannot
    /// install itself is shown on GitHub.
    pub fn install_release(self: &Arc<Self>, version: Option<String>) -> Result<bool> {
        let release = match version.filter(|version| !version.is_empty()) {
            Some(version) => self.releases.lock().iter().find(|one| one.version == version).cloned(),
            None => self.release.lock().clone(),
        }.ok_or_else(|| anyhow!("That version isn't there any more. Check again."))?;
        let Some(program) = self.host.program().filter(|_| release.program().is_some()) else {
            self.host.open(&release.page())?;
            return Ok(false);
        };
        let staged = updates::download(&release, program.parent().unwrap_or(&program))?;
        updates::swap(&staged, &program)?;
        self.host.window("restart", "")?;
        Ok(true)
    }
}
