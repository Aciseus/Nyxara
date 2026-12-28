//! Dialogs, the clipboard and everything else that Nyxara needs a window or Windows for.

use crate::frame::{Frame, NAME};
use crate::sites;
use anyhow::Result;
use nyxara_manager::app::{Host, Kinds};
use nyxara_manager::{util, windows};
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Manager;

pub struct Desk(pub Arc<Frame>);

impl Desk {
    fn dialog(&self, title: &str, kinds: Kinds) -> FileDialog {
        let mut dialog = FileDialog::new().set_title(self.0.say(title));
        for (name, endings) in kinds {
            dialog = dialog.add_filter(self.0.say(name), if endings.is_empty() { &["*"] } else { endings });
        }
        match self.0.window() { Ok(window) => dialog.set_parent(&window), Err(_) => dialog }
    }
}

impl Host for Desk {
    fn files(&self, title: &str, kinds: Kinds, many: bool) -> Vec<PathBuf> {
        let dialog = self.dialog(title, kinds);
        if many { dialog.pick_files().unwrap_or_default() } else { dialog.pick_file().into_iter().collect() }
    }

    fn folder(&self, title: &str) -> Option<PathBuf> {
        self.dialog(title, &[]).pick_folder()
    }

    fn save(&self, title: &str, name: &str, kinds: Kinds) -> Option<PathBuf> {
        self.dialog(title, kinds).set_file_name(util::safe_name(name)).save_file()
    }

    fn fetch(&self, address: &str, folder: &Path, progress: &dyn Fn(u64, u64, f64), stopped: &dyn Fn() -> bool) -> Result<PathBuf> {
        sites::fetch(&self.0, address, folder, progress, stopped)
    }

    fn copy(&self, text: &str) -> Result<()> {
        Ok(arboard::Clipboard::new()?.set_text(text)?)
    }

    fn open(&self, target: &str) -> Result<()> {
        windows::open(target)                            // only folders, the user's files and checked addresses get here
    }

    fn window(&self, what: &str, more: &str) -> Result<()> {
        self.0.act(what, more)
    }

    fn autostart(&self, on: bool) -> Result<()> {
        #[cfg(windows)]
        if let Some(program) = self.program() {
            let (run, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
            if on {
                run.set_value(NAME, &format!("\"{}\" --tray", program.display()))?;
            } else if run.get_raw_value(NAME).is_ok() {
                run.delete_value(NAME)?;
            }
        }
        Ok(())
    }

    fn downloads(&self) -> PathBuf {
        self.0.handle().ok().and_then(|handle| handle.path().download_dir().ok()).unwrap_or_else(|| util::home().join("Downloads"))
    }

    fn program(&self) -> Option<PathBuf> {
        if cfg!(debug_assertions) { None } else { std::env::current_exe().ok() }
    }
}
