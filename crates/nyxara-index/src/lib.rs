//! The stored index of a whole game: every loose file, every archive, every file in one and every text.
//!
//! `read` takes the lists out of an archive and the archives in it, `update` keeps them in a database (`store`) and reads
//! only what is new or different, one archive after the other, so that it can be stopped at any time and goes on where it
//! was. `query` understands what someone looks for, `search` finds it on all processors at once.
//!
//! `naming` finds the names of files, which archives do not have, and `words` those behind the short hashes inside files.

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_index;

pub mod naming;
pub mod query;
pub mod read;
pub mod search;
pub mod store;
pub mod update;
pub mod words;
