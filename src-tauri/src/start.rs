//! How Nyxara opens: one window for each data folder, and what to do when the last start failed.

use crate::frame::{Frame, NAME};
use crate::host::Desk;
use crate::{commands, pieces};
use anyhow::Result;
use nyxara_manager::app::App;
use nyxara_manager::manager::Manager;
use nyxara_manager::{config, crash, disk, state, updates, util, windows};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tauri::RunEvent;

/// A file that is there until the first page shows.
const STARTING: &str = "starting";
const PATIENCE: Duration = Duration::from_secs(40);

fn show(level: MessageLevel, title: &str, text: &str, buttons: MessageButtons) -> MessageDialogResult {
    MessageDialog::new().set_level(level).set_title(title).set_description(text).set_buttons(buttons).show()
}

fn unexpected(data: &Path, what: &str) {
    let text = match crash::report(data, what, None) {
        Ok(place) => format!("An unexpected error occurred. What happened is written in:\n{}", place.display()),
        Err(error) => format!("An unexpected error occurred, and it could not be written down:\n{error}"),
    };
    show(MessageLevel::Error, NAME, &text, MessageButtons::Ok);
}

/// A panic in the window's own thread is told to the user; one in a task arrives in the page as an error. Both are written down.
fn write_panics_down(data: PathBuf) {
    let window = std::thread::current().id();
    std::panic::set_hook(Box::new(move |panic| {
        if std::thread::current().id() == window { unexpected(&data, &panic.to_string()); } else { let _ = crash::report(&data, &panic.to_string(), None); }
    }));
}

/// Whether the graphics card may be used, as Settings say it.
fn card_is_off(data: &Path) -> bool {
    util::read_json::<Value>(data.join("settings.json")).is_some_and(|saved| saved["look"]["hw"] == false)
}

fn forget_the_graphics_card(data: &Path) {
    let file = data.join("settings.json");
    let mut saved = match util::read_json::<Value>(&file) {
        Some(saved) if saved.is_object() => saved,
        None if file.exists() => return,                 // it cannot be read right now: writing would wipe every other setting
        _ => json!({}),
    };
    if !saved["look"].is_object() { saved["look"] = json!({}); }
    saved["look"]["hw"] = false.into();
    let _ = util::write_json(file, &saved);
}

/// A faulty graphics driver can stop the page before it shows anything, or close Nyxara with it. Nyxara then opens without using the
/// graphics card, and remembers that. Settings, Performance switches it on again.
fn watch_the_start(frame: &Frame, app: &App, data: &Path, hidden: bool) {
    if app.awake.wait(PATIENCE) || frame.is_leaving() || !app.is_on("hw") {
        let _ = disk::remove(data.join(STARTING));
        return;
    }
    forget_the_graphics_card(data);
    if let Ok(program) = std::env::current_exe() { let _ = Command::new(program).args(hidden.then_some("--tray")).spawn(); }
    std::process::exit(0);
}

/// The library, or what the user wants when its file is damaged. Nothing: Nyxara stays closed.
fn library(data: &Path) -> Result<Option<Arc<Manager>>> {
    let damaged = match Manager::open(data.into()) {
        Err(error) if state::is_damaged(&error) => error,
        opened => return opened.map(Some),
    };
    let text = format!("The file that lists your mods is damaged ({damaged}):\n{}\n\nStart with an empty library? The damaged file is kept beside it, and your mod files stay where they are.", data.join("state.db").display());
    if show(MessageLevel::Warning, "Your library could not be read", &text, MessageButtons::YesNo) != MessageDialogResult::Yes {
        return Ok(None);
    }
    let stamp = util::now("%Y%m%d_%H%M%S");
    for part in disk::list(data)?.into_iter().filter(|part| disk::name(part).starts_with("state.db")) {
        disk::rename(&part, data.join(format!("damaged_{stamp}_{}", disk::name(&part))))?;
    }
    Manager::open(data.into()).map(Some)
}

/// The program of another Nyxara that is open, such as an older one that waits beside the clock. Nothing when it is this same one.
fn another() -> Option<PathBuf> {
    let mine = std::env::current_exe().ok()?;
    let open: Vec<PathBuf> = windows::running(&["Nyxara.exe"]).into_keys().filter(|id| *id != std::process::id()).filter_map(windows::program_of).collect();
    if open.iter().any(|program| windows::same_file(program, &mine)) { None } else { open.into_iter().next() }
}

pub fn open(hidden: bool) -> i32 {
    let data = config::data_dir();
    write_panics_down(data.clone());
    run(&data, hidden).unwrap_or_else(|error| {
        unexpected(&data, &format!("{error:?}"));
        1
    })
}

fn run(data: &Path, hidden: bool) -> Result<i32> {
    disk::make_dir(data)?;
    let bell = format!("Local\\nyxara-{}", &util::sha256(util::resolve(data).to_string_lossy().to_lowercase())[..20]);
    let Some(_lock) = windows::only_one(&data.join("open.lock"), Duration::from_secs(4))? else {       // time for the old window to close after an update
        let heard = windows::Bell::ring(&bell);
        if let Some(other) = another().filter(|_| !hidden) {
            let version = windows::file_version(&other);
            let text = format!("Another Nyxara is still open{}:\n{}\n\nThis is version {}. Only one can be open at a time: close the other one first, also its icon beside the clock, and start this one again.",
                if version.is_empty() { String::new() } else { format!(", version {}", version.strip_suffix(".0").unwrap_or(&version)) }, other.display(), config::VERSION);
            show(MessageLevel::Warning, NAME, &text, MessageButtons::Ok);
        } else if !heard { show(MessageLevel::Info, NAME, "Nyxara is already open.", MessageButtons::Ok); }
        return Ok(0);
    };
    if tauri::webview_version().is_err() {
        let text = "Nyxara shows its pages with Microsoft Edge WebView2. Windows 11 and an updated Windows 10 have it, but this computer does not.\n\nOpen Microsoft's page to install it?";
        if show(MessageLevel::Warning, NAME, text, MessageButtons::YesNo) == MessageDialogResult::Yes { windows::open("https://developer.microsoft.com/microsoft-edge/webview2/consumer/")?; }
        return Ok(1);
    }
    let starting = data.join(STARTING);
    if starting.exists() { forget_the_graphics_card(data); }     // the last start never got as far as its first page
    disk::write(&starting, b"")?;
    let without_card = card_is_off(data);
    let Some(manager) = library(data)? else { return Ok(1) };

    let frame = Arc::new(Frame::default());
    let news = frame.clone();
    let app = App::new(manager, Arc::new(Desk(frame.clone())), move |name, data| news.tell(name, data));
    frame.connect(app.clone());
    let (opens, begins, home) = (frame.clone(), app.clone(), data.to_path_buf());
    let built = tauri::Builder::default().manage(app.clone()).manage(frame.clone()).register_asynchronous_uri_scheme_protocol("nyxara", pieces::give).invoke_handler(commands::all())
        .setup(move |shell| {
            opens.open(shell.handle(), &home, without_card, hidden)?;
            begins.begin();
            let (frame, app) = (opens.clone(), begins.clone());
            std::thread::spawn(move || watch_the_start(&frame, &app, &home, hidden));
            let frame = opens.clone();
            std::thread::spawn(move || {
                let bell = windows::Bell::new(&bell);
                while bell.wait() && !frame.is_leaving() { frame.appear(); }
            });
            if !cfg!(debug_assertions) { std::thread::spawn(|| std::env::current_exe().map(|program| updates::tidy(&program))); }
            Ok(())
        }).build(tauri::generate_context!())?;
    let ends = frame.clone();
    let code = built.run_return(move |_, event| if let RunEvent::ExitRequested { code: None, api, .. } = event {
        if !ends.is_leaving() { api.prevent_exit(); }    // a window for a mod site has closed, not Nyxara
    });
    app.close();
    Ok(code)
}
