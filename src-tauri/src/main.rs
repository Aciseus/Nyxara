//! Nyxara. Without arguments it opens its window; `--engine` makes it the helper that reads archives, and everything else is a command
//! for `nyxara_manager::cli`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod frame;
mod host;
mod pieces;
mod resources;
mod sites;
mod start;

use nyxara_manager::{cli, config, engine, windows};
use std::ffi::OsString;

fn main() {
    let mut arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    resources::unpack();
    if arguments.first().is_some_and(|first| first == engine::RUN) {
        std::process::exit(nyxara_engine::run(&config::resource_dir(), arguments.into_iter().skip(1)));
    }
    let mut take = |name: &str| {
        let before = arguments.len();
        arguments.retain(|one| one != name);
        arguments.len() < before
    };
    if take("--portable") {
        std::env::set_var("NYXARA_DATA", config::program_dir().join("NyxaraData"));
    }
    if take("--elevate") && !windows::is_admin() {
        let _ = windows::relaunch_elevated();
        return;
    }
    let hidden = take("--tray");                         // opened by Windows itself, when that is switched on in Settings
    if arguments.is_empty() || arguments[0] == "gui" {
        std::process::exit(start::open(hidden));
    }
    windows::attach_console();
    std::process::exit(cli::run(arguments));
}
