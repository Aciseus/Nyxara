//! What the game's data says about all its vehicles, weapons and clothes, each as one list for looking things up. How one
//! model is painted and put together is in `models`; here nothing is drawn.
//!
//! Each list is filled file by file with `look`, in any order, and made into JSON when all files are read, for records refer to
//! others that can be in any of them.

pub mod clothes;
pub mod handling;
pub mod vehicles;
pub mod weapons;

use nyxara_formats::pso::{named, Words};
use serde_json::Value;

/// A hash as its name, and null for none.
fn name(hash: u32, words: Words) -> Value {
    if hash == 0 { Value::Null } else { named(hash, words).into() }
}

fn names(list: &[u32], words: Words) -> Value {
    list.iter().map(|hash| Value::from(named(*hash, words))).collect()
}
