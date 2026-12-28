//! Checks before the game starts, the game itself with its logs, and a report when it crashes.

use nyxara_core::error::{bail, Result};
use nyxara_manager::config::{APP_NAME, VERSION};
use nyxara_manager::diagnosis::{glob, tail};
use nyxara_manager::disk::{self, About};
use nyxara_manager::handover::program;
use nyxara_manager::manager::Manager;
use nyxara_manager::resolver::{Issue, Level};
use nyxara_manager::util::{self, check_command, hide_user};
use nyxara_manager::{runners, windows};
use parking_lot::Mutex;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Options from earlier games in the series. A build that does not know one ignores it.
pub const LAUNCH_FLAGS: [(&str, &str); 3] = [("windowed", "-windowed"), ("borderless", "-borderless"), ("nobattleye", "-nobattleye")];
/// Seconds; a game that ends sooner did not really start.
pub const QUICK: f64 = 15.0;
const LINES_AT_ONCE: usize = 120;
const READ_AT_ONCE: u64 = 256 << 10;

/// The game is an Xbox program: something has to run it, and Nyxara does not know what yet.
#[derive(Debug)]
pub struct NoRunner;

impl fmt::Display for NoRunner {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "The game is an Xbox program, so Windows cannot start it by itself. Choose the program that runs it, such as victory.exe, darner.exe, larp.exe or vodka.exe.")
    }
}

impl std::error::Error for NoRunner {}

/// How a session ended.
#[derive(Clone, Debug)]
pub struct End {
    pub code: i32,
    /// The report about a crash.
    pub report: Option<PathBuf>,
    pub seconds: f64,
    pub clean: bool,
    pub stopped: bool,
    pub tail: Vec<String>,
}

type OnLog = Box<dyn Fn(&str) + Send + Sync>;
type OnEnd = Box<dyn FnOnce(End) + Send>;

/// The running game.
pub struct Session {
    manager: Arc<Manager>,
    on_log: OnLog,
    tail: Mutex<VecDeque<String>>,
    pub clean: bool,
    stopped: AtomicBool,
    over: AtomicBool,
    started: Instant,
    process: u32,
    layers: Vec<&'static str>,
    before: BTreeSet<u32>,
    /// What was started is a window, which can stay open after the game was closed.
    window: bool,
}

impl Manager {
    /// Everything worth checking before pressing Play.
    pub fn preflight(&self) -> Result<Vec<Issue>> {
        let (mine, mut out) = (self.settings(), Vec::new());
        fn add(out: &mut Vec<Issue>, level: Level, code: &'static str, message: String) {
            out.push(Issue { level, code, message, id: String::new() });
        }
        let Some(game) = mine.game().filter(|game| game.is_dir()) else {
            add(&mut out, Level::Error, "no-game", "Game folder not set".into());
            return Ok(out);
        };
        if !game.join(&mine.exe_name).is_file() {
            add(&mut out, Level::Error, "no-exe", format!("{} not found in the game folder", mine.exe_name));
            return Ok(out);
        }
        let build = self.build();
        let updated = !mine.build_hash.is_empty() && build.hash != mine.build_hash;
        if mine.build_hash.is_empty() {
            add(&mut out, Level::Warn, "no-baseline", "No clean baseline recorded (Game > Check files)".into());
        } else if updated {
            add(&mut out, Level::Warn, "build-changed", format!("Game build changed since baseline ({} -> {}); script mods are held back until marked compatible", util::cut(&mine.build_hash, 8), util::cut(&build.hash, 8)));
        }
        let (resolution, mods) = (self.resolve()?, self.mods()?);
        let on: HashSet<String> = resolution.order.iter().cloned().collect();
        out.extend(resolution.issues);
        if on != self.state.journal()?.into_iter().map(|entry| entry.mod_id).collect() {
            add(&mut out, Level::Warn, "not-deployed", "Active profile differs from what is deployed - press Deploy first".into());
        }
        for (id, state) in self.check_ready(false)?.into_iter().filter(|(_, state)| state.level != "ok" && state.fix != "deploy") {
            let level = if state.level == "error" { Level::Error } else { Level::Warn };
            out.push(Issue { level, code: "not-ready", message: format!("{}: {}", mods[&id].name, state.long), id });
        }
        for (rel, why) in self.integrity()? {
            add(&mut out, Level::Warn, "integrity", format!("deployed file {rel} is {why}"));
        }
        if updated && self.archives_in_use() {
            add(&mut out, Level::Warn, "archives-old", "The game was updated after your archive mods were installed. Install them again in the RPF Manager".into());
        }
        Ok(out)
    }

    /// A zip with the list of mods, what is wrong with them, and the logs, to send along with a report of a problem.
    pub fn diagnostics(&self, reason: &str, game_tail: &[String]) -> Result<PathBuf> {
        let (mine, build, profile, resolution, mods) = (self.settings(), self.build(), self.active_profile()?, self.resolve()?, self.mods()?);
        let target = self.paths.diagnostics().join(format!("diag_{}.zip", util::now("%Y%m%d_%H%M%S")));
        disk::make_parent(&target)?;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&target).about(&target)?);
        let mut add = |name: &str, text: &str| -> Result<()> {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            Ok(zip.write_all(hide_user(text).as_bytes())?)
        };
        let order = if resolution.order.is_empty() { "-".into() } else { resolution.order.join(", ") };
        let mut summary = vec![
            format!("{APP_NAME} {VERSION}"), format!("reason: {reason}"), format!("time: {}", util::now("%Y-%m-%d %H:%M:%S")), format!("os: {}", windows::system_name()),
            format!("game_dir: {}", mine.game_dir), format!("exe: {}", mine.exe_name), format!("build hash: {}  version: {}", build.hash, build.version),
            format!("baseline hash: {}  version: {}", mine.build_hash, mine.build_version), format!("profile: {}", profile.name), format!("enabled mods (load order): {order}"), String::new(), "Issues:".into(),
        ];
        summary.extend(resolution.issues.iter().map(|issue| format!("  [{}] {}: {}", issue.level.name(), issue.id, issue.message)));
        add("summary.txt", &summary.join("\n"))?;
        let list: Vec<_> = mods.values().map(|one| json!({"id": one.id, "name": one.name, "version": one.version, "enabled": resolution.order.contains(&one.id), "files": one.files.len(), "has_scripts": one.has_scripts})).collect();
        add("mods.json", &serde_json::to_string_pretty(&list)?)?;
        add("profile.json", &serde_json::to_string_pretty(&json!({"name": profile.name, "mods": profile.mods}))?)?;
        let mut rows = String::from("rel,mod,digest,hash_algorithm,backup,status\r\n");
        for entry in self.state.journal()? {
            let cells = [&entry.rel, &entry.mod_id, &entry.sha, &entry.hash_algorithm, entry.backup.as_deref().unwrap_or(""), &entry.status].map(|cell| if cell.contains([',', '"', '\n']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell.into() });
            rows.push_str(&format!("{}\r\n", cells.join(",")));
        }
        add("journal.csv", &rows)?;
        if !game_tail.is_empty() {
            add("game_log_tail.txt", &game_tail.join("\n"))?;
        }
        if let Some(game) = mine.game().filter(|game| game.is_dir()) {
            for path in glob(&game, &mine.log_globs) {
                add(&format!("game_logs/{}", disk::below(&path, &game)), &String::from_utf8_lossy(&tail(&path, 2_000_000)?))?;
            }
        }
        let log = self.paths.logs().join("app.log");
        if log.exists() {
            add("app.log", &String::from_utf8_lossy(&tail(&log, 500_000)?))?;
        }
        zip.finish()?;
        self.log(&format!("Diagnostics bundle written: {}", target.display()));
        Ok(target)
    }

    /// The program to start with its arguments, and the folder it works in.
    fn launch_command(&self, extra: &[String]) -> Result<(PathBuf, Vec<String>, PathBuf)> {
        let mine = self.settings();
        let exe = mine.game().unwrap_or_default().join(&mine.exe_name);
        if !exe.is_file() {
            bail!("{} was not found.", exe.display());
        }
        let program = runners::starter(&program(&mine).or_else(|| runners::program_in(Path::new(&mine.runner_dir))).ok_or(NoRunner)?);
        let console = match mine.console.as_str() {      // larp's own advice: Series X needs a card with 16 GB
            "auto" => if windows::video_memory() >= 15 << 30 { "series-x" } else { "series-s" },
            other => other,
        };
        let (arguments, folder) = runners::start_command(&program, &exe, console, extra);
        check_command(&program, arguments.iter().map(String::as_str))?;
        Ok((program, arguments, folder))
    }

    /// Start the game. `on_log` hears the logs of the game and its loaders, `on_end` how it ended.
    pub(crate) fn start_session(self: &Arc<Self>, arguments: &[String], clean: bool, on_log: OnLog, on_end: OnEnd) -> Result<Arc<Session>> {
        let (program, arguments, folder) = self.launch_command(arguments)?;
        let name = disk::name(&program).to_lowercase();
        let layers: Vec<&str> = runners::PROGRAMS.iter().map(|(file, _)| *file).filter(|file| *file != name).collect();
        let before = windows::running(&layers).into_keys().collect();
        let mut command = Command::new(&program);
        command.args(arguments).current_dir(folder).stdin(Stdio::null()).envs(self.launcher_variables());
        if clean {
            command.env("LARP_NO_MODS", "1");            // larp and VODKA
        }
        let child = command.spawn().about(&program)?;
        self.log(&format!("Started {} (process {}) {} mods", disk::name(&program), child.id(), if clean { "without" } else { "with" }));
        let session = Arc::new(Session {
            manager: self.clone(), on_log, tail: Mutex::default(), clean, stopped: AtomicBool::new(false), over: AtomicBool::new(false), started: Instant::now(), process: child.id(), layers, before,
            window: runners::STARTERS.iter().any(|(_, window)| *window == name),
        });
        let (reader, waiter) = (session.clone(), session.clone());
        let reading = std::thread::spawn(move || reader.follow());
        std::thread::spawn(move || waiter.wait(child, reading, on_end));
        Ok(session)
    }
}

impl Session {
    /// Layers that a launcher such as Foxhound.exe started for this session.
    fn layers_now(&self) -> Vec<u32> {
        windows::running(&self.layers).into_keys().filter(|id| !self.before.contains(id)).collect()
    }

    /// End a game that no longer answers.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        windows::end_programs(std::iter::once(self.process).chain(self.layers_now()));
    }

    pub fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    pub fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The last lines of the logs.
    pub fn tail(&self) -> Vec<String> {
        self.tail.lock().iter().cloned().collect()
    }

    /// One message for many lines: a log can grow by thousands of lines a second.
    fn emit(&self, lines: Vec<String>) {
        let text = if lines.len() > LINES_AT_ONCE {
            format!("({} more lines, see the log file)\n{}", lines.len() - LINES_AT_ONCE, lines[lines.len() - LINES_AT_ONCE..].join("\n"))
        } else {
            lines.join("\n")
        };
        let mut tail = self.tail.lock();
        tail.extend(lines);
        let old = tail.len().saturating_sub(2000);
        tail.drain(..old);
        drop(tail);
        (self.on_log)(&text);
    }

    fn follow(&self) {
        let mut read: HashMap<PathBuf, u64> = HashMap::new();
        for round in 0.. {
            let last = self.is_over();
            let mine = self.manager.settings();
            let mods = mine.mods();
            let places = [mine.game(), mods.clone(), mods.and_then(|mods| mods.parent().map(Path::to_path_buf)), mine.runner()];
            let (mut lines, mut seen) = (Vec::new(), HashSet::new());
            for path in places.into_iter().flatten().flat_map(|place| glob(&place, &mine.log_globs)).filter(|path| seen.insert(path.clone())) {
                let Ok(size) = disk::size(&path) else { continue };
                let known = read.insert(path.clone(), size).unwrap_or(if round == 0 { size } else { 0 });
                let start = if size < known { 0 } else { known }.max(size.saturating_sub(READ_AT_ONCE));
                let mut data = Vec::new();
                if size > start && std::fs::File::open(&path).and_then(|mut file| file.seek(SeekFrom::Start(start)).and_then(|_| file.take(size - start).read_to_end(&mut data))).is_ok() {
                    let name = disk::name(&path);
                    lines.extend(String::from_utf8_lossy(&data).lines().filter(|line| !line.trim().is_empty()).map(|line| format!("[{name}] {line}")));
                }
            }
            if !lines.is_empty() { self.emit(lines); }
            if last { return; }
            for _ in 0..7 {
                if !self.is_over() { std::thread::sleep(Duration::from_millis(100)); }
            }
        }
    }

    /// A launcher with a window: the session lasts as long as the game that it starts, not as long as the window is open.
    fn wait_for_window(&self, child: &mut Child) -> i32 {
        let (mut seen, mut quiet, mut ended) = (false, 0, None::<Instant>);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if !self.layers_now().is_empty() {
                (seen, quiet) = (true, 0);
                continue;
            }
            quiet += 1;
            if seen && quiet >= 3 {
                return 0;                                // the game was closed, the window may stay
            }
            if let Ok(Some(status)) = child.try_wait() {
                let code = status.code().unwrap_or(-1);
                let since = ended.get_or_insert_with(Instant::now).elapsed();
                if self.stopped.load(Ordering::Relaxed) || code != 0 || since > Duration::from_secs(20) {
                    return code;                         // another window of it may have taken over, so it gets some time
                }
            }
        }
    }

    fn wait(&self, mut child: Child, reading: std::thread::JoinHandle<()>, on_end: OnEnd) {
        let mut code = if self.window && cfg!(windows) { self.wait_for_window(&mut child) } else { child.wait().ok().and_then(|status| status.code()).unwrap_or(-1) };
        if cfg!(windows) {                               // a launcher may end while the game it started goes on
            std::thread::sleep(Duration::from_secs(2));
            while !self.layers_now().is_empty() {
                code = 0;
                std::thread::sleep(Duration::from_millis(1500));
            }
        }
        std::thread::sleep(Duration::from_millis(600));
        self.over.store(true, Ordering::Relaxed);
        let _ = reading.join();
        let (manager, seconds, stopped, tail) = (&self.manager, self.seconds(), self.stopped.load(Ordering::Relaxed), self.tail());
        let handed_on = code == 0 && seconds < 5.0;      // the launcher of a store started the real game and quit
        let mut report = None;
        if code != 0 && !stopped {
            manager.error(&format!("Game exited with code {code}: building crash diagnostics"));
            match manager.diagnostics(&format!("exit code {code}"), &tail[tail.len().saturating_sub(500)..]) {
                Ok(path) => report = Some(path),
                Err(error) => manager.error(&format!("Could not build diagnostics: {error}")),
            }
        } else if handed_on {
            manager.warn("Process exited immediately: looks like a launcher hand-off; not purging on exit.");
        } else {
            manager.log("The game was closed.");
        }
        let cleaned = manager.mods_back().and_then(|_| if manager.settings().purge_on_exit && !handed_on { manager.purge().map(|_| ()) } else { Ok(()) });
        if let Err(error) = cleaned {
            manager.error(&format!("Clean-up after the game failed: {error}"));
        }
        on_end(End { code, report, seconds, clean: self.clean, stopped, tail });
    }
}
