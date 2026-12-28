//! The window itself: how it opens and closes, its icon beside the clock, and the news it passes on to the page.

use anyhow::{anyhow, Result};
use nyxara_manager::app::App;
use nyxara_manager::{windows, words};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, DragDropEvent, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};

pub const NAME: &str = "Nyxara";
pub const MAIN: &str = "main";
const TRAY: &str = "nyxara";
const ITEMS: [(&str, &str); 2] = [("open", "Open Nyxara"), ("quit", "Quit")];
const DARK: Color = Color(12, 12, 12, 255);
/// How often a page that stops is loaded again.
const DEATHS: u32 = 3;

/// Something that happened, for the page.
#[derive(Clone, Serialize)]
pub struct Told {
    name: String,
    data: Value,
}

#[derive(Default)]
pub struct Frame {
    handle: OnceLock<AppHandle>,
    app: OnceLock<Arc<App>>,
    news: Mutex<Option<Channel<Told>>>,
    leaving: AtomicBool,
    /// The user knows that Nyxara stays beside the clock.
    told: AtomicBool,
    big: AtomicBool,
    deaths: AtomicU32,
    items: Mutex<Vec<(MenuItem<Wry>, &'static str)>>,
}

impl Frame {
    pub fn connect(&self, app: Arc<App>) {
        let _ = self.app.set(app);
    }

    pub fn handle(&self) -> Result<&AppHandle> {
        self.handle.get().ok_or_else(|| anyhow!("The window is not open."))
    }

    pub fn window(&self) -> Result<WebviewWindow> {
        self.handle()?.get_webview_window(MAIN).ok_or_else(|| anyhow!("The window is not open."))
    }

    pub fn is_leaving(&self) -> bool {
        self.leaving.load(Ordering::Relaxed)
    }

    pub fn listen(&self, news: Channel<Told>) {
        *self.news.lock() = Some(news);
    }

    /// Pass something on to the page. Before the page listens it asks for everything itself.
    pub fn tell(&self, name: &str, data: Value) {
        if let Some(news) = &*self.news.lock() { let _ = news.send(Told { name: name.into(), data }); }
    }

    /// A sentence in the language of the user.
    pub fn say(&self, text: &str) -> String {
        self.app.get().map_or_else(|| text.into(), |app| words::say(&app.chosen("lang"), text))
    }

    // ------------------------------------------------------------ opening
    pub fn open(self: &Arc<Self>, handle: &AppHandle, data: &Path, without_card: bool, hidden: bool) -> Result<()> {
        let _ = self.handle.set(handle.clone());
        let mut arguments = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --enable-unsafe-swiftshader".to_string();
        if without_card { arguments += " --disable-gpu"; }       // models also draw without a graphics card
        let (mut wide, mut high) = (1440.0, 900.0);
        if let Some(screen) = handle.primary_monitor()? {
            let room = screen.work_area().size.to_logical::<f64>(screen.scale_factor());
            (wide, high) = (f64::min(wide, room.width * 0.92), f64::min(high, room.height * 0.92));
        }
        let window = WebviewWindowBuilder::new(handle, MAIN, WebviewUrl::default()).title(NAME).inner_size(wide, high).min_inner_size(760.0, 520.0).center().decorations(false).shadow(true)
            .visible(false).background_color(DARK).data_directory(data.join("webview")).additional_browser_args(&arguments).browser_accelerator_keys(cfg!(debug_assertions)).general_autofill_enabled(false)
            .on_navigation(|address| matches!((address.scheme(), address.host_str()), ("http", Some("tauri.localhost" | "localhost")) | ("tauri", _))).build()?;
        self.guard(&window)?;
        let frame = self.clone();
        window.on_window_event(move |event| frame.happened(event));
        self.make_tray(handle)?;
        let stays = self.app.get().is_some_and(|app| app.is_on("tray"));
        if hidden && stays {
            self.told.store(true, Ordering::Relaxed);
            self.to_tray();
        } else {
            window.show()?;
        }
        Ok(())
    }

    /// No menu of a browser in the page, and a page that stops is loaded again.
    #[cfg(windows)]
    fn guard(self: &Arc<Self>, window: &WebviewWindow) -> Result<()> {
        use webview2_com::ProcessFailedEventHandler;
        let (frame, page) = (self.clone(), window.clone());
        Ok(window.with_webview(move |view| {
            let wired: ::windows::core::Result<()> = (|| unsafe {
                let core = view.controller().CoreWebView2()?;
                let settings = core.Settings()?;
                settings.SetAreDefaultContextMenusEnabled(cfg!(debug_assertions))?;
                settings.SetIsStatusBarEnabled(false)?;
                settings.SetIsBuiltInErrorPageEnabled(false)?;
                let stopped = ProcessFailedEventHandler::create(Box::new(move |_, about| {
                    let mut kind = Default::default();
                    if let Some(about) = about { about.ProcessFailedKind(&mut kind)?; }
                    // 1 and 2: what draws the page has ended, or no longer answers. The other helpers come back by themselves.
                    if matches!(kind.0, 1 | 2) { frame.page_gone(&page, kind.0); }
                    Ok(())
                }));
                core.add_ProcessFailed(&stopped, &mut 0)
            })();
            if let Err(error) = wired { eprintln!("{error}"); }
        })?)
    }

    #[cfg(not(windows))]
    fn guard(self: &Arc<Self>, _window: &WebviewWindow) -> Result<()> {
        Ok(())
    }

    fn page_gone(&self, page: &WebviewWindow, kind: i32) {
        if let Some(app) = self.app.get() { app.manager.error(&format!("The page stopped (code {kind}).")); }
        if !self.is_leaving() && self.deaths.fetch_add(1, Ordering::Relaxed) < DEATHS { let _ = page.reload(); }
    }

    fn happened(self: &Arc<Self>, event: &WindowEvent) {
        match event {
            WindowEvent::Resized(_) => {
                let big = self.window().is_ok_and(|window| window.is_maximized().unwrap_or(false));
                if self.big.swap(big, Ordering::Relaxed) != big { self.tell("window", json!({"big": big})); }
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                self.close();
            }
            WindowEvent::DragDrop(DragDropEvent::Enter { paths, .. }) if !paths.is_empty() => self.tell("drag", json!({"on": true})),
            WindowEvent::DragDrop(DragDropEvent::Leave) => self.tell("drag", json!({"on": false})),
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => if let Some(app) = self.app.get() { app.files_dropped(paths.clone()); },
            _ => {}
        }
    }

    // ------------------------------------------------------------ the icon beside the clock
    fn make_tray(self: &Arc<Self>, handle: &AppHandle) -> Result<()> {
        let items = ITEMS.map(|(id, text)| MenuItem::with_id(handle, id, text, true, None::<&str>).map(|item| (item, text)));
        let [open, quit] = items;
        let (open, quit) = (open?, quit?);
        let menu = Menu::with_items(handle, &[&open.0, &quit.0])?;
        *self.items.lock() = vec![open, quit];
        let (chosen, clicked) = (self.clone(), self.clone());
        let mut tray = TrayIconBuilder::with_id(TRAY).tooltip(NAME).menu(&menu).show_menu_on_left_click(false)
            .on_menu_event(move |_, event| if event.id() == "open" { chosen.appear(); } else if event.id() == "quit" { chosen.leave(); })
            .on_tray_icon_event(move |_, event| if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) { clicked.appear(); });
        if let Some(icon) = handle.default_window_icon() { tray = tray.icon(icon.clone()); }
        tray.build(handle)?.set_visible(false)?;
        Ok(())
    }

    fn show_icon(&self, on: bool) {
        if let Some(tray) = self.handle().ok().and_then(|handle| handle.tray_by_id(TRAY)) { let _ = tray.set_visible(on); }
    }

    fn to_tray(&self) {
        for (item, text) in &*self.items.lock() { let _ = item.set_text(self.say(text)); }
        self.show_icon(true);
        if let Ok(window) = self.window() { let _ = window.hide(); }
        if !self.told.swap(true, Ordering::Relaxed) {
            let text = self.say("Nyxara stays here. Choose Quit to close it, or turn this off in Settings.");
            if let Some(tray) = self.handle().ok().and_then(|handle| handle.tray_by_id(TRAY)) {
                // Nyxara has one icon, and the first gets the number 1
                let _ = tray.with_inner_tray_icon(move |icon| windows::balloon(icon.window_handle() as isize, 1, NAME, &text));
            }
        }
    }

    // ------------------------------------------------------------ what the buttons of the title bar ask for
    pub fn appear(&self) {
        if let Ok(window) = self.window() {
            let _ = window.show();
            if window.is_minimized().unwrap_or(false) { let _ = window.unminimize(); }
            let _ = window.set_focus();
        }
        self.show_icon(false);
    }

    fn close(&self) {
        if !self.is_leaving() && self.app.get().is_some_and(|app| app.is_on("tray")) { self.to_tray(); } else { self.leave(); }
    }

    /// Close Nyxara for good.
    pub fn leave(&self) {
        if self.leaving.swap(true, Ordering::AcqRel) { return; }
        self.show_icon(false);
        if let Ok(window) = self.window() { let _ = window.hide(); }
        if let Some(app) = self.app.get() { app.close(); }
        if let Ok(handle) = self.handle() { handle.exit(0); }
    }

    pub fn act(&self, what: &str, more: &str) -> Result<()> {
        let window = self.window()?;
        match what {
            "min" => window.minimize()?,
            "max" if window.is_maximized()? => window.unmaximize()?,
            "max" => window.maximize()?,
            "drag" => window.start_dragging()?,
            "close" => self.close(),
            "away" => self.to_tray(),
            "quit" => self.leave(),
            "colour" => if let Some(colour) = colour(more) { window.set_background_color(Some(colour))?; },
            "admin" => {
                windows::relaunch_elevated()?;
                self.leave();
            }
            "restart" => {
                std::process::Command::new(std::env::current_exe()?).spawn()?;
                self.leave();
            }
            _ => {}
        }
        Ok(())
    }
}

/// `#rrggbb`
fn colour(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.is_ascii())?;
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color(part(0)?, part(2)?, part(4)?, 255))
}

#[cfg(test)]
mod tests {
    use super::{colour, Color};

    #[test]
    fn colours_are_six_digits() {
        assert_eq!(colour("#0c10ff"), Some(Color(12, 16, 255, 255)));
        for wrong in ["", "#fff", "0c10ff0", "#0c10fg", "#äöü"] { assert_eq!(colour(wrong), None, "{wrong}"); }
    }
}
