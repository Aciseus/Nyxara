//! `nyxara_mods.log`: what the loader does. Nyxara reads from it which files of the changed archives the game has read
//! (`mod reads`), from the lines `read <archive> 0x<from> +0x<length>`.

use std::fmt::Arguments;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

static LOG: Mutex<Option<File>> = Mutex::new(None);

/// Starts a new log. Without one, if the file cannot be written, the loader works all the same.
pub fn open(path: &Path) {
    let Ok(mut file) = File::create(path) else { return };
    // so that every editor knows how letters outside of English are written
    let _ = file.write_all("\u{FEFF}".as_bytes());
    *LOG.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
}

/// Adds a line. It is in the file at once, so it is there even if the game stops right after it.
pub fn write(line: Arguments) {
    if let Some(file) = &mut *LOG.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = file.write_all(format!("{line}\r\n").as_bytes());
    }
}

macro_rules! note {
    ($($text:tt)*) => { $crate::journal::write(format_args!($($text)*)) };
}
pub(crate) use note;
