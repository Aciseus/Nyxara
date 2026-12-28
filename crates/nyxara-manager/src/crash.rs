//! What went wrong when Nyxara itself fails, written down for the user. It holds no names of theirs.

use crate::disk;
use crate::manager::Manager;
use crate::util::{self, hide_user};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn report(folder: &Path, what: &str, manager: Option<&Manager>) -> Result<PathBuf> {
    let profile = manager.map_or_else(|| "unavailable\n".to_string(), |manager| match manager.active_profile() {
        Ok(profile) => format!("name: {}\nrunner: {}\nmods: {:?}\n", profile.name, profile.runner_id, profile.mods),
        Err(error) => format!("could not be read: {error}\n"),
    });
    let file = folder.join("logs").join("crash_report.txt");
    disk::write_in(&file, hide_user(&format!("Nyxara crash report\ncreated: {}\n\nActive profile state:\n{profile}\nWhat happened:\n{what}\n", util::now("%Y-%m-%d %H:%M:%S"))))?;
    Ok(file)
}
