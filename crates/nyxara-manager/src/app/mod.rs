//! What the window can ask for. The window sends a name and plain data; nothing outside the list in `commands` can be reached.
//!
//! There is no window in here: `Host` opens dialogs, folders and the clipboard, and `emit` sends news to the page.

#[macro_use]
mod collecting;
mod commands;
mod comparing;
mod files;
mod folders;
mod game;
mod jobs;
mod library;
mod live;
mod look;
mod profiles;
mod saving;
mod shop;
mod shown;
mod builds;
mod tools;

pub use collecting::Fitted;
pub use commands::NAMES;
pub use library::Switch;
pub use tools::Moved;

use indexmap::IndexMap;
use nyxara_core::error::Result;
use nyxara_manager::found::Found;
use nyxara_manager::library::Update;
use nyxara_manager::manager::Manager;
use nyxara_manager::session::Session;
use nyxara_manager::updates::Release;
use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LOG_LINES: usize = 3000;

/// A name for a kind of file, and its endings. No endings: every file.
pub type Kinds<'a> = &'a [(&'a str, &'a [&'a str])];
const ANY_FILE: Kinds = &[("All files", &[])];

/// What only a window can do. Every call may come from any thread and waits for its answer.
pub trait Host: Send + Sync {
    fn files(&self, title: &str, kinds: Kinds, many: bool) -> Vec<PathBuf>;
    fn folder(&self, title: &str) -> Option<PathBuf>;
    fn save(&self, title: &str, name: &str, kinds: Kinds) -> Option<PathBuf>;
    /// Get one file from a mod site the way a browser does, with the site's own page when it wants something from the user first.
    fn fetch(&self, address: &str, folder: &Path, progress: &dyn Fn(u64, u64, f64), stopped: &dyn Fn() -> bool) -> Result<PathBuf>;
    fn copy(&self, text: &str) -> Result<()>;
    /// A folder, a file or an https address, in the program that Windows uses for it.
    fn open(&self, target: &str) -> Result<()>;
    fn window(&self, what: &str, more: &str) -> Result<()>;
    /// Open with Windows, in the tray.
    fn autostart(&self, on: bool) -> Result<()>;
    fn downloads(&self) -> PathBuf;
    /// The program that a new version replaces. Nothing while Nyxara is being developed.
    fn program(&self) -> Option<PathBuf>;
}

/// Something that happens once and can be waited for.
#[derive(Default)]
pub struct Signal(Mutex<bool>, Condvar);

impl Signal {
    pub fn set(&self) {
        *self.0.lock() = true;
        self.1.notify_all();
    }

    /// True once it has happened, false when the time is up before.
    pub fn wait(&self, time: Duration) -> bool {
        let (mut done, end) = (self.0.lock(), Instant::now() + time);
        while !*done {
            if self.1.wait_until(&mut done, end).timed_out() { return *done; }
        }
        true
    }
}

pub struct App {
    pub manager: Arc<Manager>,
    host: Arc<dyn Host>,
    emit: Box<dyn Fn(&str, Value) + Send + Sync>,
    closing: AtomicBool,
    /// The page has asked for its first state.
    pub awake: Signal,
    /// Nyxara is closing: whoever sleeps wakes up.
    rest: Signal,
    activity: Mutex<VecDeque<Value>>,
    loader: Mutex<VecDeque<Value>>,
    session: Mutex<Option<Arc<Session>>>,
    starting: AtomicBool,
    folder_mark: Mutex<Option<library::Mark>>,
    hand: Mutex<Vec<Found>>,
    mod_updates: Mutex<IndexMap<String, Update>>,
    release: Mutex<Option<Release>>,
    releases: Mutex<Vec<Release>>,
    deleted: Mutex<Option<(String, Vec<u8>)>>,
    notes: Mutex<()>,
    heroes: [&'static str; 2],
    shop: shop::Shop,
    files: files::Files,
    collecting: collecting::Collecting,
}

impl App {
    pub fn new(manager: Arc<Manager>, host: Arc<dyn Host>, emit: impl Fn(&str, Value) + Send + Sync + 'static) -> Arc<Self> {
        let at = nyxara_manager::gamefiles::stamp() as usize;
        let letters = ["A", "B", "C", "D", "E", "F"];
        let app = Arc::new(Self {
            shop: shop::Shop::new(manager.paths.catalog()), files: Default::default(), collecting: Default::default(), manager, host, emit: Box::new(emit), closing: AtomicBool::new(false), awake: Signal::default(),
            rest: Signal::default(), activity: Default::default(), loader: Default::default(), session: Default::default(), starting: AtomicBool::new(false),
            folder_mark: Default::default(), hand: Default::default(), mod_updates: Default::default(), release: Default::default(), releases: Default::default(),
            deleted: Default::default(), notes: Default::default(), heroes: [letters[at % 6], letters[(at + 1 + at / 6 % 5) % 6]],
        });
        let hears = Arc::downgrade(&app);
        app.manager.journal.listen(move |kind, text| if let Some(app) = hears.upgrade() {
            let line = json!([nyxara_manager::util::now("%H:%M:%S"), kind.word(), text]);
            keep(&app.activity, [line.clone()]);
            app.tell("log", json!({"list": "activity", "lines": [line]}));
        });
        app
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    // ------------------------------------------------------------ news for the page
    fn tell(&self, name: &str, data: Value) {
        if !self.is_closing() { (self.emit)(name, data); }
    }

    /// Tell the page how everything is now.
    fn push(&self) {
        if self.is_closing() { return; }
        match self.state() {
            Ok(state) => self.tell("state", state),
            Err(error) => self.manager.warn(&format!("The list could not be read: {error}")),
        }
    }

    fn toast(&self, title: &str, text: &str, kind: &str) {
        self.tell("toast", json!({"t": title, "x": text, "kind": kind}));
    }

    /// Run something beside the window. What goes wrong is logged and shown, never lost.
    fn beside(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) -> Result<()> + Send + 'static) {
        if self.is_closing() { return; }
        let app = self.clone();
        std::thread::spawn(move || {
            if let Err(error) = work(&app) {
                if app.is_closing() { return; }
                app.manager.error(&error.to_string());
                app.toast("That didn't work", &error.to_string(), "warn");
            }
        });
    }

    fn busy(&self, what: &str, on: bool) {
        self.tell("busy", json!({"what": what, "on": on}));
    }

    // ------------------------------------------------------------ start and end
    /// What happens once, beside the window, after it is open.
    pub fn begin(self: &Arc<Self>) {
        self.beside(|app| {
            let (chosen, moved);
            {
                let _only = app.manager.alone();
                chosen = !app.manager.settings().saves_dir.is_empty();
                for note in app.manager.startup_check()? { app.manager.warn(&note); }
                app.empty_trash()?;
                let freed = app.manager.sweep_leftovers(None);
                if freed >= 1 << 20 { app.manager.log(&format!("{} MB left over from earlier runs was removed.", nyxara_manager::util::thousands((freed >> 20) as i64))); }
                moved = app.manager.move_in()?;
                let mine = app.manager.settings();
                if mine.mods_dir.is_empty() && !mine.mods_dir_chosen && !mine.game_dir.is_empty() {
                    let installed = !app.manager.state.journal()?.is_empty();
                    app.manager.find_mods_folder()?;
                    if installed && app.manager.resolve()?.errors().next().is_none() {
                        app.manager.deploy(false)?;      // these mods were in a folder that the game does not read
                    }
                }
                app.manager.relink()?;                   // the launcher may have been open the last time
            }
            app.mirror(false);
            app.look_by_hand();
            app.push();
            if moved {
                app.awake.wait(Duration::from_secs(60));
                app.toast("Your mods have moved", "They are in Nyxara's own folder now, not in the folder of your launcher. Your launcher finds them there.", "ok");
            }
            if chosen && app.manager.settings().saves_dir.is_empty() {       // it was Nyxara's own
                app.awake.wait(Duration::from_secs(60));                      // the page has to be there to show it
                app.toast("Save games for each profile is off", "The folder you had chosen is Nyxara's own. Choose the game's save folder in Settings.", "warn");
            }
            app.watch_mods();
            Ok(())
        });
        self.beside(|app| {
            app.warm_shop(false);
            app.track();
            Ok(())
        });
        self.beside(|app| {
            let _ = app.look_for_release();
            Ok(())
        });
    }

    pub fn close(&self) {
        self.closing.store(true, Ordering::Relaxed);
        self.rest.set();
        self.stop_jobs();
        self.manager.rest_engine();
        for film in self.files.films.lock().drain(..) { let _ = nyxara_manager::disk::remove(film.1); }
    }
}

/// Put lines at the end of a list that never grows beyond what the page shows.
fn keep(list: &Mutex<VecDeque<Value>>, lines: impl IntoIterator<Item = Value>) {
    let mut list = list.lock();
    list.extend(lines);
    let more = list.len().saturating_sub(LOG_LINES);
    list.drain(..more);
}

/// "1 file", "2 files"
fn several(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}
