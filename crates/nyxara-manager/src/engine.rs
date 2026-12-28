//! The engine in a process of its own. Nyxara starts itself once more with `--engine`, so Stop can end a task at any moment, and a
//! broken file in the game cannot take the window with it.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::config::{has_game, GAME_EXE};
use nyxara_manager::disk::About;
use nyxara_manager::downloads::Cancelled;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{self, check_command};
use nyxara_manager::windows::quietly;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// The argument that makes Nyxara the engine.
pub const RUN: &str = "--engine";
/// The helper ends by itself after so long without a question.
const IDLE: Duration = Duration::from_secs(180);
const PATIENCE: Duration = Duration::from_secs(120);
const STOPPED: &str = "The helper stopped. Try again.";

/// The arguments of a run, from texts and paths.
#[macro_export]
macro_rules! args {
    ($($one:expr),* $(,)?) => { vec![$(std::ffi::OsString::from($one)),*] };
}

/// Why a run failed, with what it had written until then.
#[derive(Debug)]
pub struct Failed {
    pub why: String,
    pub output: Vec<u8>,
}

impl fmt::Display for Failed {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        out.write_str(&self.why)
    }
}

impl std::error::Error for Failed {}

/// How a run is followed.
#[derive(Clone, Copy, Default)]
pub struct Watch<'a> {
    pub on_line: Option<&'a (dyn Fn(&str) + Sync)>,
    pub stopped: Option<&'a (dyn Fn() -> bool + Sync)>,
    /// The run is ended once so many bytes have arrived. 0: all of them.
    pub limit: usize,
}

type Answer = std::result::Result<Vec<u8>, String>;

/// One engine that stays open and answers many questions at once.
pub struct Desk {
    game: PathBuf,
    child: Mutex<Child>,
    input: Mutex<Option<ChildStdin>>,
    /// Who waits for which answer. Nothing once the helper has ended.
    open: Mutex<Option<HashMap<u64, Sender<Answer>>>>,
    last: Mutex<Instant>,
    number: AtomicU64,
}

impl Desk {
    fn start(mut command: Command, game: &Path) -> Result<Arc<Self>> {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (input, output) = (child.stdin.take(), child.stdout.take().ok_or_else(|| anyhow!(STOPPED))?);
        let desk = Arc::new(Self { game: game.into(), child: Mutex::new(child), input: Mutex::new(input), open: Mutex::new(Some(HashMap::new())), last: Mutex::new(Instant::now()), number: AtomicU64::new(0) });
        let (hears, dozes) = (desk.clone(), desk.clone());
        std::thread::Builder::new().name("engine answers".into()).spawn(move || hears.listen(BufReader::with_capacity(1 << 20, output)))?;
        std::thread::Builder::new().name("engine rest".into()).spawn(move || dozes.doze())?;
        Ok(desk)
    }

    fn alive(&self) -> bool {
        self.open.lock().is_some()
    }

    fn listen(&self, mut output: impl BufRead) {
        let mut line = Vec::new();
        while output.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            let Ok(head) = serde_json::from_slice::<Value>(&line) else { break };
            line.clear();
            let mut body = vec![0; head["n"].as_u64().unwrap_or(0) as usize];
            if output.read_exact(&mut body).is_err() {
                break;
            }
            let waits = self.open.lock().as_mut().and_then(|open| open.remove(&head["id"].as_u64()?));
            if let Some(waits) = waits {
                let said = if head["ok"] == true { Ok(body) } else { Err(head["why"].as_str().unwrap_or("This file can't be read.").into()) };
                let _ = waits.send(said);
            }
        }
        *self.open.lock() = None;                        // nobody answers those any more: they hear it, because their line is cut
        let mut child = self.child.lock();
        let _ = child.kill();
        let _ = child.wait();
    }

    fn doze(&self) {
        while self.alive() {
            std::thread::sleep(Duration::from_secs(5));
            if self.open.lock().as_ref().is_some_and(HashMap::is_empty) && self.last.lock().elapsed() > IDLE {
                self.close();
            }
        }
    }

    pub fn ask(&self, what: &str, more: Value) -> Result<Vec<u8>> {
        let (number, (says, hears)) = (self.number.fetch_add(1, Ordering::Relaxed) + 1, channel());
        let mut question = Map::from_iter([("id".to_string(), json!(number)), ("do".into(), what.into())]);
        if let Value::Object(more) = more { question.extend(more); }
        let mut line = serde_json::to_vec(&question)?;
        line.push(b'\n');
        self.open.lock().as_mut().ok_or_else(|| anyhow!(STOPPED))?.insert(number, says);
        *self.last.lock() = Instant::now();
        let sent = self.input.lock().as_mut().is_some_and(|input| input.write_all(&line).and_then(|_| input.flush()).is_ok());
        let said = if sent { hears.recv_timeout(PATIENCE) } else { Err(RecvTimeoutError::Disconnected) };
        if let Some(open) = self.open.lock().as_mut() { open.remove(&number); }
        *self.last.lock() = Instant::now();
        match said {
            Ok(said) => said.map_err(|why| anyhow!(why)),
            Err(RecvTimeoutError::Timeout) => bail!("This file took too long to read."),
            Err(RecvTimeoutError::Disconnected) => bail!(STOPPED),
        }
    }

    fn close(&self) {
        *self.input.lock() = None;                       // it ends with its input
        for _ in 0..40 {
            if !self.alive() { return; }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.lock().kill();
    }
}

/// The objects in what a run has written, one on each line.
pub fn rows(output: &[u8]) -> Vec<Value> {
    output.split(|&byte| byte == b'\n').filter(|line| line.starts_with(b"{")).filter_map(|line| serde_json::from_slice(line).ok()).collect()
}

impl Manager {
    /// The game folder, once it is one.
    pub fn game_folder(&self) -> Result<PathBuf> {
        let mine = self.settings();
        if !has_game(&mine.game_dir) {
            bail!("Choose the game folder that contains {GAME_EXE} first.");
        }
        Ok(util::resolve(&mine.game_dir))
    }

    fn engine_command(&self, arguments: &[OsString]) -> Result<(Command, PathBuf)> {
        let (game, names) = (self.game_folder()?, &self.archives.names);
        let program = util::env_path("NYXARA_PROGRAM").map_or_else(std::env::current_exe, Ok)?;       // the tests have one of their own
        let mut all = args![RUN, "--json", "--exe", game.join(GAME_EXE)];
        if names.is_file() || arguments.first().is_some_and(|first| first == "names") {
            all.extend(args!["--names", names]);
        }
        all.extend_from_slice(arguments);
        let texts: Vec<_> = all.iter().map(|one| one.to_string_lossy()).collect();
        check_command(&program, texts.iter().map(|one| &**one))?;
        let mut command = Command::new(program);
        quietly(command.args(&all).current_dir(&game));
        let threads = self.settings().look("thr").to_string();
        if ["2", "4", "8", "16"].contains(&threads.as_str()) {
            command.env("RAYON_NUM_THREADS", threads);
        }
        Ok((command, game))
    }

    /// One task of the engine, in the game folder. Returns what it wrote.
    pub fn run_engine(&self, arguments: Vec<OsString>, watch: Watch) -> Result<Vec<u8>> {
        let (mut command, _) = self.engine_command(&arguments)?;
        let program = PathBuf::from(command.get_program());
        let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().about(&program)?;
        let (Some(mut output), Some(errors)) = (child.stdout.take(), child.stderr.take()) else { bail!(STOPPED) };
        let (child, over) = (Mutex::new(child), AtomicBool::new(false));
        let stopped = || watch.stopped.is_some_and(|stopped| stopped());
        let tells = watch.limit == 0 && !arguments.first().is_some_and(|first| first == "texts" || first == "catalog");
        let (parts, cut, said, status) = std::thread::scope(|scope| -> Result<_> {
            // it can be busy for minutes without a word, so waiting for its output is no way to hear that someone pressed Stop
            scope.spawn(|| while !over.load(Ordering::Relaxed) {
                if stopped() {
                    let _ = child.lock().kill();
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            });
            let listener = scope.spawn(|| {
                let mut said = Vec::new();
                for line in BufReader::new(errors).split(b'\n').map_while(|line| line.ok()) {
                    let line = String::from_utf8_lossy(&line).trim().to_string();
                    if let Some(hears) = watch.on_line.filter(|_| !line.is_empty()) { hears(&line); }
                    said.push(line);
                }
                said
            });
            let (mut parts, mut block, mut cut, mut told) = (Vec::new(), vec![0; 1 << 16], false, 0);
            while let Ok(read @ 1..) = output.read(&mut block) {
                parts.extend_from_slice(&block[..read]);
                if let Some(hears) = watch.on_line.filter(|_| tells) {
                    while let Some(end) = parts[told..].iter().position(|&byte| byte == b'\n') {
                        let line = String::from_utf8_lossy(&parts[told..told + end]).trim().to_string();
                        told += end + 1;
                        if !line.is_empty() && !line.starts_with('{') { hears(&line); }
                    }
                }
                cut = watch.limit > 0 && parts.len() >= watch.limit;
                if cut {
                    let _ = child.lock().kill();
                    break;
                }
            }
            drop(output);
            let status = loop {
                match child.lock().try_wait() {
                    Ok(None) => {}
                    ended => break ended,
                }
                std::thread::sleep(Duration::from_millis(2));
            };
            over.store(true, Ordering::Relaxed);
            Ok((parts, cut, listener.join().unwrap_or_default(), status?))
        })?;
        if stopped() {
            return Err(Cancelled.into());
        }
        if !cut && !status.is_some_and(|status| status.success()) {
            let named = said.iter().rev().find_map(|line| line.strip_prefix("error:")).map(str::trim).filter(|line| !line.is_empty());
            let reason = named.or_else(|| said.iter().rev().map(String::as_str).find(|line| !line.is_empty())).unwrap_or("The archive could not be read.");
            return Err(Failed { why: pattern!(r"`?\bnyxara ").replace_all(reason, "RPF Manager ").into_owned(), output: parts }.into());
        }
        Ok(parts)
    }

    /// A task that needs no watching.
    pub fn run_task(&self, arguments: Vec<OsString>) -> Result<Vec<u8>> {
        self.run_engine(arguments, Watch::default())
    }

    /// The engine as a helper that stays open, for models, textures, sounds and pieces of the map.
    fn desk(&self) -> Result<Arc<Desk>> {
        let game = self.game_folder()?;
        let mut desk = self.archives.desk.lock();
        if let Some(open) = desk.as_ref().filter(|open| open.alive() && open.game == game) {
            return Ok(open.clone());
        }
        if let Some(old) = desk.take() { std::thread::spawn(move || old.close()); }
        let (command, _) = self.engine_command(&args!["serve", &game])?;
        let new = Desk::start(command, &game)?;
        *desk = Some(new.clone());
        Ok(new)
    }

    pub fn ask_engine(&self, what: &str, more: Value) -> Result<Vec<u8>> {
        self.desk()?.ask(what, more)
    }

    /// An answer that is JSON.
    pub fn ask_json(&self, what: &str, more: Value) -> Result<Value> {
        Ok(serde_json::from_slice(&self.ask_engine(what, more)?)?)
    }

    /// Close the helper. It starts again when it is needed.
    pub fn rest_engine(&self) {
        let open = self.archives.desk.lock().take();
        if let Some(desk) = open { desk.close(); }
    }
}
