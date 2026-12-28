//! Everything Nyxara does without a window: mods, profiles, the game's archives, and the shop.

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_manager;

#[macro_use]
pub mod util;

pub mod adapters;
pub mod app;
pub mod archives;
pub mod bisect;
pub mod catalog;
pub mod cli;
pub mod compare;
pub mod config;
pub mod crash;
pub mod deployer;
pub mod diagnosis;
pub mod disk;
pub mod downloads;
pub mod engine;
pub mod filters;
pub mod finder;
pub mod found;
pub mod gamefiles;
pub mod handover;
pub mod html;
pub mod ingestion;
pub mod library;
pub mod log;
pub mod manager;
pub mod manifest;
pub mod merger;
pub mod mirror;
pub mod net;
pub mod picks;
pub mod pictures;
pub mod places;
pub mod profiles;
pub mod ready;
pub mod records;
pub mod resolver;
pub mod runners;
pub mod saves;
pub mod session;
pub mod share;
pub mod stage;
pub mod state;
pub mod trust;
pub mod updates;
pub mod vault;
pub mod windows;
pub mod words;
pub mod world;

#[cfg(test)]
mod tests;
