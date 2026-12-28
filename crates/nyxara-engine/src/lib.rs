//! Nyxara's engine: the tasks that the app and the command line give it. `commands` has them.
//!
//! What it can do is in the other crates: `nyxara-core` opens archives, `nyxara-formats` decodes the files in them,
//! `nyxara-index` keeps the list of everything. Here are the tasks themselves: `listing` shows and saves, `collect` saves all of one sort, `package` looks at many
//! archives at once, `edit`, `pack` and `mods` make changed copies of archives and mods, `serve` answers the window.
//!
//! Nyxara runs it in a process of its own (`nyxara --engine …`), once for each task, so that a task can be stopped and a broken file
//! cannot take the window down.

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_engine;

mod collect;
mod commands;
mod edit;
mod listing;
mod mods;
mod pack;
mod package;
mod serve;

use nyxara_core::explain::{cause, explain};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(test)]
use nyxara_core::testing as tests;

/// The folder with the files that Nyxara brings. The loader for mods lies there.
static HOME: OnceLock<PathBuf> = OnceLock::new();

/// Carries out one task and says how it went: 0 if all went well, 1 after an error, 2 for arguments that make no sense. The results go
/// to the standard output.
pub fn run(home: &Path, arguments: impl IntoIterator<Item = OsString>) -> i32 {
    HOME.get_or_init(|| home.into());
    let line = std::iter::once(OsString::from("nyxara")).chain(arguments).collect();
    // some formats are nested deeply, more than the first thread of a program has room for
    let task = std::thread::Builder::new().stack_size(16 << 20).spawn(move || answer(line));
    task.map_or(101, |task| task.join().unwrap_or(101))
}

fn answer(line: Vec<OsString>) -> i32 {
    match commands::run(line) {
        Ok(()) => 0,
        // whoever was reading has seen enough
        Err(error) if cause(&error).is_some_and(|io| io.kind() == ErrorKind::BrokenPipe) => 0,
        Err(error) => {
            eprintln!("error: {}", explain(&error));
            1
        }
    }
}
