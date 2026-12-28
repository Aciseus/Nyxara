//! The networks that choose a body's movements (`MoVE`, version 19). A file has one or more, one after the other, each with the
//! signals it listens to, its settings, and a tree of nodes: machines that go from state to state, and in each state clips that are
//! mixed. As JSON a network has its signals, settings and machines with their states and the ways between these.
//!
//! A place in the tree is counted from the number that says it. The nodes that mix clips have a form for each kind, and only what all
//! nodes have in common is told of them.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{value, Cursor};
use nyxara_formats::pso::{named, Words};
use serde_json::{json, Value};

const MAGIC: &[u8] = b"MoVE";
const VERSION: u32 = 19;
/// A machine, one inside of a movement, and a movement.
const MACHINE: u16 = 1;
const INNER_MACHINE: u16 = 3;
const MOVEMENT: u16 = 22;
/// Trees are never this deep; a damaged one could lead in circles.
const DEEPEST: usize = 32;

pub fn is_one(contents: &[u8]) -> bool {
    contents.starts_with(MAGIC) && value(contents, 4) == Some(VERSION)
}

/// The kinds of nodes by their numbers.
fn kind(number: u16) -> String {
    const KNOWN: [(u16, &str); 21] = [
        (1, "machine"), (3, "inner machine"), (4, "blend of two"), (5, "sum of two"), (6, "filter"), (9, "reach"), (10, "blend"), (11, "clip"), (12, "motion with parameters"), (13, "expression"), (15, "capture"), (17, "sum"),
        (18, "as it is"), (19, "merge of two"), (20, "pose"), (21, "merge"), (22, "movement"), (25, "network"), (28, "reference"), (31, "swinging parts"), (40, "layers"),
    ];
    KNOWN.iter().find(|known| known.0 == number).map_or_else(|| number.to_string(), |known| known.1.to_string())
}

/// All networks of a file.
pub fn to_json(contents: &[u8], words: Words) -> Result<Value> {
    let mut file = Cursor { bytes: contents, at: 0 };
    let mut all = Vec::new();
    let mut left = contents.len();
    // behind the last one is nothing but zeros
    while left >= 0x20 && contents[contents.len() - left..].starts_with(MAGIC) {
        let start = contents.len() - left;
        let (network, length) = network(&mut file, contents, start, words).with_context(|| format!("network {}", all.len() + 1))?;
        all.push(network);
        left -= length;
    }
    ensure!(!all.is_empty(), "this is no network of movements");
    Ok(json!({ "networks": all }))
}

fn network(file: &mut Cursor, contents: &[u8], start: usize, words: Words) -> Result<(Value, usize)> {
    file.take(4)?;
    let version = file.get::<u32>()?;
    ensure!(version == VERSION, "version {version} is not known");
    file.take(12)?;
    let (own, length) = (file.get::<u32>()?, file.get::<u32>()? as usize);
    file.take(4)?;
    let names = |file: &mut Cursor| -> Result<Vec<u32>> { let count = file.get::<u32>()?; file.list(count as usize) };
    let (signals, flags) = (names(file)?, names(file)?);
    let _ending = file.get::<u32>()?;
    let count = file.get::<u32>()?;
    let mut parameters = Vec::new();
    for _ in 0..count {
        let (name, sort) = (file.get::<u32>()?, file.get::<u8>()?);
        let sort = ["number", "flag", "clip", "animation", "expressions"].get(sort as usize).map_or_else(|| if sort == 7 { "filter".to_string() } else { sort.to_string() }, |sort| sort.to_string());
        parameters.push(json!({ "name": named(name, words), "sort": sort }));
    }
    file.take(10)?;
    let nodes = length.checked_sub(12 + 4 * (signals.len() + flags.len())).context("its length is less than what is in it")?;
    let nodes = file.take(nodes)?;
    let end = nodes.as_ptr() as usize + nodes.len() - contents.as_ptr() as usize;
    let tree = Tree { bytes: nodes, words };
    let list = |hashes: &[u32]| hashes.iter().map(|hash| named(*hash, words)).collect::<Vec<_>>();
    Ok((json!({ "network": named(own, words), "signals": list(&signals), "flags": list(&flags), "parameters": parameters, "root": tree.node(0, 0) }), end - start))
}

struct Tree<'a> {
    bytes: &'a [u8],
    words: Words<'a>,
}

impl Tree<'_> {
    fn get<T: nyxara_core::resource::Value>(&self, at: usize) -> Option<T> {
        value(self.bytes, at)
    }

    /// The place that the number at `at` leads to.
    fn follow(&self, at: usize) -> Option<usize> {
        at.checked_add_signed(self.get::<i32>(at)? as isize).filter(|place| *place + 8 <= self.bytes.len())
    }

    fn name(&self, at: usize) -> Value {
        self.get::<u32>(at).filter(|hash| *hash != 0).map_or(Value::Null, |hash| named(hash, self.words).into())
    }

    /// A node with what is under it; nothing where the file does not have one.
    fn node(&self, at: usize, deep: usize) -> Value {
        let Some(sort) = self.get::<u16>(at).filter(|_| deep < DEEPEST) else { return Value::Null };
        let mut node = json!({ "name": self.name(at + 4), "sort": kind(sort) });
        let ways = || -> Option<Vec<Value>> {
            let count = self.get::<u8>(at + 0x13)?;
            if count == 0 { return Some(Vec::new()); }
            let mut place = self.follow(at + 0x24)?;
            (0..count).map(|_| {
                let length = self.get::<u32>(place + 0x10).filter(|length| *length >= 0x4C)? as usize;
                let to = self.follow(place + 0x48).map_or(Value::Null, |to| self.name(to + 4));
                let way = json!({ "to": to, "seconds": self.get::<f32>(place + 0x1C) });
                place += length;
                Some(way)
            }).collect()
        };
        match sort {
            MACHINE | INNER_MACHINE => {
                let count = self.get::<u8>(at + 0x12).unwrap_or(0) as usize;
                let first = if sort == MACHINE { Some(at + 0x58) } else { self.get::<u32>(at + 0x58).and_then(|inputs| Some(at + 0x5C + 4usize.checked_mul(inputs as usize)?)) };
                let state = |number: usize| {
                    let row = first? + 8 * number;
                    self.get::<u64>(row)?;
                    Some(json!({ "state": self.name(row), "is": self.follow(row + 4).map_or(Value::Null, |child| self.node(child, deep + 1)) }))
                };
                let start = self.follow(at + 8).map_or(Value::Null, |first| self.name(first + 4));
                (node["first"], node["states"], node["ways"]) = (start, (0..count).filter_map(state).collect(), ways().into());
            }
            MOVEMENT => {
                let root = self.follow(at + 8).filter(|root| *root != at);
                (node["shows"], node["ways"]) = (root.map_or(Value::Null, |root| self.node(root, deep + 1)), ways().into());
            }
            _ => {}
        }
        node
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::joaat;
    use nyxara_formats::animation::network::*;

    /// A machine with two states: one a movement that shows a clip, the other the same.
    fn file() -> Vec<u8> {
        let put = |bytes: &mut Vec<u8>, at: usize, number: u32| bytes[at..at + 4].copy_from_slice(&number.to_le_bytes());
        let mut nodes = vec![0u8; 0x100];
        put(&mut nodes, 0, 1);
        put(&mut nodes, 4, joaat("walk"));
        put(&mut nodes, 8, 0x68 - 8);
        (nodes[0x12], nodes[0x13]) = (2, 0);
        for (row, name) in [(0x58, "slow"), (0x60, "fast")] {
            put(&mut nodes, row, joaat(name));
            put(&mut nodes, row + 4, (0x68 - (row + 4)) as u32);
        }
        put(&mut nodes, 0x68, 22);
        put(&mut nodes, 0x6C, joaat("slow"));
        put(&mut nodes, 0x70, 0x28);
        nodes[0x68 + 0x13] = 1;
        put(&mut nodes, 0x68 + 0x24, 0x14);
        put(&mut nodes, 0x98, 11);
        // the way to the machine itself, which takes half a second
        let way = 0xA0;
        put(&mut nodes, way + 0x10, 0x50);
        put(&mut nodes, way + 0x1C, 0.5f32.to_bits());
        put(&mut nodes, way + 0x48, (-((way + 0x48) as i32)) as u32);
        let mut file = b"MoVE\x13\0\0\0".to_vec();
        file.extend([0; 12]);
        for number in [joaat("net"), 12 + 4 + nodes.len() as u32, 0, 1, joaat("stop"), 0, 0, 1, joaat("speed")] { file.extend(number.to_le_bytes()); }
        file.push(0);
        file.extend([0; 10]);
        file.extend(nodes);
        file
    }

    #[test]
    fn machines_and_their_states() {
        let words = |hash: u32| ["walk", "slow", "fast", "net", "stop", "speed"].into_iter().find(|word| joaat(word) == hash).map(str::to_string);
        let two = [file(), file()].concat();
        let made = to_json(&two, &words).unwrap();
        assert_eq!(made["networks"].as_array().unwrap().len(), 2);
        let one = &made["networks"][1];
        assert_eq!((&one["network"], &one["signals"], &one["parameters"]), (&json!("net"), &json!(["stop"]), &json!([{ "name": "speed", "sort": "number" }])));
        let root = &one["root"];
        assert_eq!((&root["name"], &root["first"], root["states"].as_array().unwrap().len(), &root["states"][1]["state"]), (&json!("walk"), &json!("slow"), 2, &json!("fast")));
        let state = &root["states"][0]["is"];
        assert_eq!((&state["sort"], &state["shows"]["sort"], &state["ways"]), (&json!("movement"), &json!("clip"), &json!([{ "to": "walk", "seconds": 0.5 }])));
        // it ends anywhere
        for length in (0..file().len()).step_by(3) { let _ = to_json(&file()[..length], &words); }
        assert!(is_one(&two) && to_json(b"MoVE", &words).is_err());
    }
}
