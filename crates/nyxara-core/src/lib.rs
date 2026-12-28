//! Reads and writes the archives of GTA VI (RPF9).
//!
//! An archive starts with a table of contents, which is encrypted: `exe` takes the keys from the player's own copy of
//! the game's program, `crypto` and `seal` use them, `table` reads the table. `rpf` opens an archive and reads the
//! files in it, `write` makes changed copies, `verify` checks one, `inspect` says what is wrong
//! with a damaged one, and `rescue` gets files out of it without its table. Nothing of the game is in here.
//!
//! An archive has no names of its files, only their hashes: `names` keeps a list of names, `hash` turns them into
//! hashes; `short` has those of the short hashes inside files. `context` puts all of this together and follows paths into archives in archives.
//!
//! Many files of the game are resources, whose parts point at each other: `resource` reads those, and the decoders in
//! `nyxara-formats` build on it. `kind` says what sort of file something is, `platform` has what is not the same on every
//! console, `plugin` runs the player's own converters, `explain` puts errors into words that help, and `bytes` is what the
//! others are built on.

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_core;

pub mod error;
pub mod rpf;
pub mod table;
pub mod write;
pub mod verify;
pub mod inspect;
pub mod rescue;

pub mod exe;
pub mod crypto;
mod seal;

pub mod hash;
pub mod names;
pub mod short;
pub mod context;

pub mod kind;
pub mod resource;
pub mod platform;
pub mod plugin;
pub mod bytes;
pub mod explain;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use context::{safe, Ctx, NoEntry};
