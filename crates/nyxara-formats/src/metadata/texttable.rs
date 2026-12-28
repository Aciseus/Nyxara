//! Text tables: what the game says and shows in one language, by the hash of a label.
//!
//! A table is a resource with a list of parts (address 0x38, number 0x4C), each with 16 bytes: what it is, its length and
//! its address.
//! - `TEXTS`: texts, one after another, each with a zero at its end. A part has 1 MiB at most, and there can be more.
//! - `VALUES`: 16 bytes each, the last 8 of them with the part of a text (from 4 on) in the lowest 20 bits, and its place
//!   in the part above these.
//! - `LABELS`: a hash map in groups. A group has 16 marks of a byte and 16 places of 16 bytes: the label, and the number
//!   of its value above 24 bits that say what it leads to. The mark of a place is the lowest 7 bits of the label, or 0x80
//!   for an empty one. The bits above these give the group. If that is full, the next one with room is taken.
//! - `ROOT`: the number of groups, and of labels.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::hash::joaat;
use nyxara_core::resource::Resource;
use std::collections::{BTreeMap, HashMap};

const TEXTS: u32 = 0x10;
const LABELS: u32 = 0x101;
const VALUES: u32 = 0xA847_8889;
const ROOT: u32 = 0x9933_1089;

const PARTS: usize = 0x38;
const COUNT: usize = 0x4C;
/// How many pages the game keeps. 0 stands for all.
const KEPT: usize = 0x4E;

/// The address of the first byte.
const START: u64 = 0x5000_0000;

const IN_GROUP: usize = 16;
const GROUP: usize = IN_GROUP * 17;
const EMPTY: u8 = 0x80;
/// A label that leads to a value.
const TO_VALUE: u64 = 1;
/// The number of the first part with texts.
const FIRST: u64 = 4;
const LONGEST_PART: usize = 1 << 20;

/// The end of a table is loaded in steps of this many bytes, so a table that grows does so by whole ones.
const STEP: usize = 1 << 16;
const LARGEST: usize = 32 << 20;

pub fn is_table(contents: &[u8]) -> bool {
    contents.get(0x10..0x14) == Some(b"0DRP")
}

/// A part of a table.
#[derive(Clone, Copy)]
struct Part {
    /// Where the list of parts tells about it.
    listed: usize,
    at: usize,
    length: usize,
}

impl Part {
    fn of<'a>(&self, contents: &'a [u8]) -> &'a [u8] {
        &contents[self.at..self.at + self.length]
    }

    /// Puts other contents for the part at the end of the file.
    fn move_to_end(&self, file: &mut Vec<u8>, contents: &[u8]) {
        file.resize(file.len().next_multiple_of(16), 0);
        let address = START + file.len() as u64;
        file.extend_from_slice(contents);
        put(file, self.listed + 4, &(contents.len() as u32).to_le_bytes());
        put(file, self.listed + 8, &address.to_le_bytes());
    }
}

fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

struct Table<'a> {
    contents: &'a [u8],
    texts: Vec<Part>,
    values: Part,
    map: Part,
    root: Option<Part>,
    /// Each label, and the place of the word that says where its text is.
    labels: Vec<(u32, usize)>,
}

impl<'a> Table<'a> {
    /// None for resources of the same kind without texts.
    fn read(contents: &'a [u8]) -> Result<Option<Table<'a>>> {
        ensure!(is_table(contents), "this is no text table");
        let file = Resource::new(contents, contents.len());
        let count = file.get::<u16>(COUNT)? as usize;
        ensure!(count < 64, "a table with {count} parts");
        let list = file.target(PARTS)?;
        let (mut texts, mut found) = (Vec::new(), HashMap::new());
        for listed in (0..count).map(|number| list + 16 * number) {
            let [kind, length] = file.get::<[u32; 2]>(listed)?;
            let part = Part { listed, at: file.target(listed + 8)?, length: length as usize };
            file.part(part.at, part.length)?;
            if kind == TEXTS {
                texts.push(part);
            } else {
                found.insert(kind, part);
            }
        }
        let (Some(values), Some(map), false) = (found.get(&VALUES), found.get(&LABELS), texts.is_empty()) else { return Ok(None) };
        let (values, map) = (*values, *map);
        // the marks of a group are never like the place of a label
        let labels = nyxara_core::resource::values::<[u64; 2]>(map.of(contents)).filter_map(|[label, leads]| {
            let number = (leads >> 24) as usize;
            let fits = label <= u32::MAX as u64 && leads & 0xFF_FFFF == TO_VALUE && number < values.length / 16;
            fits.then_some((label as u32, values.at + 16 * number + 8))
        }).collect();
        let root = found.get(&ROOT).copied().filter(|root| root.length >= 16);
        Ok(Some(Table { contents, texts, values, map, root, labels }))
    }

    /// Where the text is that the word at `at` leads to. None if it leads to something else.
    fn text(&self, at: usize) -> Result<Option<std::ops::Range<usize>>> {
        let word = Resource::new(self.contents, 0).get::<u64>(at)?;
        let Some(number) = (word & 0xF_FFFF).checked_sub(FIRST) else { return Ok(None) };
        let part = self.texts.get(number as usize).with_context(|| format!("a text in part {number}, which is missing"))?;
        let from = (word >> 20) as usize;
        let rest = part.of(self.contents).get(from..).context("a text behind the end of its part")?;
        let length = rest.iter().position(|byte| *byte == 0).unwrap_or(rest.len());
        Ok(Some(part.at + from..part.at + from + length))
    }
}

/// The texts in the order of their labels. None for resources of the same kind that have none.
pub fn entries(contents: &[u8]) -> Result<Option<Vec<(u32, String)>>> {
    let Some(table) = Table::read(contents)? else { return Ok(None) };
    let mut texts = BTreeMap::new();
    for (label, at) in &table.labels {
        if let Some(text) = table.text(*at)? {
            texts.entry(*label).or_insert_with(|| String::from_utf8_lossy(&contents[text]).into_owned());
        }
    }
    Ok(Some(texts.into_iter().collect()))
}

/// Puts new texts into a table. If there are several for a label, the last one counts, but one that is in the table
/// already does not: a mod can have a whole table with a few changes, and does not undo those of others.
///
/// A text goes over the old one if it is not longer, so that the file stays as it is otherwise. All others go behind the
/// last texts, which move to the end of the file, and new labels get new values, which move there too.
pub fn apply(contents: &[u8], texts: &[(u32, String)]) -> Result<Vec<u8>> {
    let table = Table::read(contents)?.context("there are no texts in this file")?;
    let known: HashMap<u32, usize> = table.labels.iter().copied().collect();
    let mut old = HashMap::new();
    for (label, at) in &known {
        if let Some(text) = table.text(*at)? {
            old.insert(*label, text);
        }
    }
    // the new texts with their order
    let mut new: HashMap<u32, (usize, &str)> = HashMap::new();
    for (number, (label, text)) in texts.iter().enumerate() {
        if old.get(label).is_none_or(|old| contents[old.clone()] != *text.as_bytes()) {
            ensure!(!text.contains('\0'), "the text for 0x{label:08X} has a zero in it, which would end it");
            new.insert(*label, (number, text));
        }
    }
    let mut order: Vec<(u32, &str)> = new.iter().map(|(label, (_, text))| (*label, *text)).collect();
    order.sort_unstable_by_key(|(label, _)| new[label].0);

    // Labels can share a text, and one can start in the middle of another's.
    let mut starts: Vec<(usize, u32)> = old.iter().map(|(label, text)| (text.start, *label)).collect();
    starts.sort_unstable();
    let fits = |label: u32, text: &str| {
        let place = old.get(&label)?;
        let others = &starts[starts.partition_point(|start| start.0 < place.start)..starts.partition_point(|start| start.0 < place.end)];
        let same = |(start, other): &(usize, u32)| *start == place.start && new.get(other).is_some_and(|new| new.1 == text);
        let first = table.texts.iter().any(|part| part.at == place.start) || contents[place.start - 1] == 0;
        (text.len() <= place.len() && first && others.iter().all(same)).then(|| place.clone())
    };
    let mut file = contents.to_vec();
    order.retain(|(label, text)| {
        let place = fits(*label, text);
        if let Some(place) = &place {
            file[place.clone()].fill(0);
            put(&mut file, place.start, text.as_bytes());
        }
        place.is_none()
    });
    if order.is_empty() {
        return Ok(file);
    }

    let last = table.texts[table.texts.len() - 1];
    let mut part = last.of(&file).to_vec();
    let mut added = Vec::new();
    for (label, text) in order {
        let word = (part.len() as u64) << 20 | (FIRST + table.texts.len() as u64 - 1);
        part.extend(text.bytes().chain([0]));
        match known.get(&label) {
            Some(at) => put(&mut file, *at, &word.to_le_bytes()),
            None => added.push((label, word)),
        }
    }
    ensure!(part.len() <= LONGEST_PART, "the new texts are too long: the last part of the table would have {} bytes, and can have {LONGEST_PART}", part.len());
    last.move_to_end(&mut file, &part);
    if !added.is_empty() {
        add(&table, &mut file, &added)?;
    }
    file.resize(file.len().next_multiple_of(STEP), 0);
    ensure!(file.len() < LARGEST, "the table would have {} bytes, which is too much", file.len());
    put(&mut file, KEPT, &[0; 2]);
    Ok(file)
}

/// Adds labels, each with the word for its value.
fn add(table: &Table, file: &mut Vec<u8>, added: &[(u32, u64)]) -> Result<()> {
    let root = table.root.context("the table does not say how many labels it has, so there can be no new ones")?;
    let groups = table.map.length / GROUP;
    ensure!(table.map.length % GROUP == 0 && groups.is_power_of_two(), "the labels of the table are not in groups of {IN_GROUP}, so there can be no new ones");
    let used = table.map.of(file).chunks_exact(GROUP).flat_map(|group| &group[..IN_GROUP]).filter(|mark| **mark != EMPTY).count();
    // the game's own tables are not fuller than this either
    let most = groups * IN_GROUP / 8 * 7;
    ensure!(used + added.len() <= most, "the table has room for {most} labels, and would have {}", used + added.len());

    let mut values = table.values.of(file).to_vec();
    for (label, word) in added {
        let number = values.len() as u64 / 16;
        values.extend([0, *word].iter().flat_map(|half: &u64| half.to_le_bytes()));
        let map = &mut file[table.map.at..][..table.map.length];
        let (group, place) = room(map, *label).context("the table is full")?;
        map[group * GROUP + place] = *label as u8 & 0x7F;
        put(map, group * GROUP + IN_GROUP + 16 * place, &[*label as u64, number << 24 | TO_VALUE].map(u64::to_le_bytes).concat());
    }
    table.values.move_to_end(file, &values);
    put(file, root.at + 4, &((used + added.len()) as u32).to_le_bytes());
    Ok(())
}

/// The groups of a map in the order that a label is looked for in them.
fn way(map: &[u8], label: u32) -> impl Iterator<Item = usize> {
    let groups = map.len() / GROUP;
    (0..groups).map(move |step| (label as usize / 128 + step) % groups)
}

/// The group and the place in it for a new label.
fn room(map: &[u8], label: u32) -> Option<(usize, usize)> {
    way(map, label).find_map(|group| Some((group, map[group * GROUP..][..IN_GROUP].iter().position(|mark| *mark == EMPTY)?)))
}

/// Reads the texts from JSON: an object with labels, or their hashes as `0x` and 8 digits.
pub fn from_json(json: &[u8]) -> Result<Vec<(u32, String)>> {
    let texts: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(json).context("this is no JSON object with texts")?;
    texts.into_iter().map(|(label, text)| {
        let digits = label.strip_prefix("0x").filter(|digits| digits.len() == 8);
        let hash = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok()).unwrap_or_else(|| joaat(&label));
        match text {
            serde_json::Value::String(text) => Ok((hash, text)),
            other => nyxara_core::error::bail!("what {label} has is no text: {other}"),
        }
    }).collect()
}

/// Tables for tests.
#[cfg(any(test, feature = "testing"))]
pub mod making {
    use nyxara_core::resource::making::Put;
    use nyxara_formats::metadata::texttable::*;

    pub const CASH: u32 = 0x7C40_7083;

    /// A table with room for 14 labels. Each is given with the place of its text in the only part with texts.
    pub fn made(texts: &[u8], labels: &[(u32, u64)]) -> Vec<u8> {
        let mut map = vec![0; GROUP];
        map[..IN_GROUP].fill(EMPTY);
        let mut values = Vec::new();
        for (number, (label, place)) in labels.iter().enumerate() {
            let (_, at) = room(&map, *label).unwrap();
            map[at] = *label as u8 & 0x7F;
            map.put(IN_GROUP + 16 * at, label.to_le_bytes());
            map.put(IN_GROUP + 16 * at + 8, ((number as u64) << 24 | TO_VALUE).to_le_bytes());
            values.extend([0, place << 20 | FIRST].map(u64::to_le_bytes).concat());
        }
        let root = [1, labels.len() as u32, 1, 0].map(u32::to_le_bytes).concat();
        let mut file = vec![0; 0xA0];
        file.put(0x10, b"0DRP");
        file.put_address(PARTS, 0x60);
        file.put(COUNT, [4]);
        for (number, (kind, part)) in [(TEXTS, texts), (VALUES, &values[..]), (LABELS, &map[..]), (ROOT, &root[..])].into_iter().enumerate() {
            let at = file.len();
            file.extend_from_slice(part);
            file.resize(file.len().next_multiple_of(16), 0);
            file.put(0x60 + 16 * number, [kind, part.len() as u32].map(u32::to_le_bytes).concat());
            file.put_address(0x68 + 16 * number, at);
        }
        file
    }

    /// A table with the one text "Cash".
    pub fn table() -> Vec<u8> {
        made(b"Cash\0", &[(CASH, 0)])
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::Put;
    use nyxara_core::resource::values;
    use nyxara_formats::metadata::texttable::*;
    use nyxara_formats::metadata::texttable::making::{made, table, CASH};

    fn texts(contents: &[u8]) -> Vec<(u32, String)> {
        entries(contents).unwrap().unwrap()
    }

    fn with(contents: &[u8], new: &[(u32, &str)]) -> Vec<u8> {
        apply(contents, &new.iter().map(|(label, text)| (*label, text.to_string())).collect::<Vec<_>>()).unwrap()
    }

    /// The number of a label's value, as the game finds it.
    fn find(map: &[u8], label: u32) -> Option<u64> {
        for group in way(map, label) {
            let group = &map[group * GROUP..][..GROUP];
            for (mark, place) in group.iter().zip(values::<[u64; 2]>(&group[IN_GROUP..])) {
                if *mark == label as u8 & 0x7F && place[0] == label as u64 {
                    return Some(place[1] >> 24);
                }
            }
            if group[..IN_GROUP].contains(&EMPTY) {
                break;
            }
        }
        None
    }

    #[test]
    fn texts_and_other_resources() {
        assert_eq!(texts(&table()), [(CASH, "Cash".to_string())]);
        let mut other = table();
        other.put(0x60, [0x11]);
        assert!(entries(&other).unwrap().is_none() && apply(&other, &[]).is_err());
        assert!(entries(b"0DRP").is_err() && entries(&table()[..0x100]).is_err());
        let mut read = from_json(br#"{"0x7C407083": "a", "cash": "b", "0x12": "c"}"#).unwrap();
        read.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(read, [(CASH, "a".into()), (joaat("cash"), "b".into()), (joaat("0x12"), "c".into())]);
        assert!(from_json(b"[]").is_err() && from_json(br#"{"a": 1}"#).unwrap_err().to_string().contains("what a has"));
    }

    #[test]
    fn longer_texts_go_to_the_end() {
        let mut old = table();
        old.put(KEPT, [1]);
        assert_eq!(with(&old, &[(CASH, "Cash")]), old);
        let new = with(&old, &[(CASH, "Much money")]);
        assert_eq!((texts(&new), new.len(), &new[KEPT..KEPT + 2]), (vec![(CASH, "Much money".to_string())], STEP, &[0, 0][..]));
        // only the last one of several is there, and the one that is in the table does not count
        assert_eq!(with(&old, &[(CASH, "Something"), (CASH, "Much money")]), new);
        assert_eq!(with(&old, &[(CASH, "Much money"), (CASH, "Cash")]), new);
        assert!(apply(&old, &[(CASH, "a\0b".into())]).is_err());
        assert!(apply(&old, &[(CASH, "a".repeat(LONGEST_PART))]).unwrap_err().to_string().contains("too long"));
    }

    #[test]
    fn shorter_texts_go_over_the_old_ones() {
        let new = with(&table(), &[(CASH, "Ca")]);
        assert_eq!((new.len(), &new[0xA0..0xA5], texts(&new)), (table().len(), &b"Ca\0\0\0"[..], vec![(CASH, "Ca".to_string())]));

        // two labels: one of them has the end of the other's text
        let shared = made(b"Cash\0", &[(CASH, 0), (0x1234, 1)]);
        assert_eq!(texts(&shared), [(0x1234, "ash".to_string()), (CASH, "Cash".to_string())]);
        for (new, now) in [((CASH, "Dosh"), ["ash", "Dosh"]), ((0x1234, "ump"), ["ump", "Cash"])] {
            let new = with(&shared, &[new]);
            assert!(new.len() > shared.len());
            assert_eq!(texts(&new).iter().map(|text| &text.1[..]).collect::<Vec<_>>(), now);
        }
        // both have the same text: it can be changed for both, not for one
        let shared = made(b"Cash\0", &[(CASH, 0), (0x1234, 0)]);
        let new = with(&shared, &[(CASH, "Dosh"), (0x1234, "Dosh")]);
        assert_eq!((new.len(), &new[0xA0..0xA5]), (shared.len(), &b"Dosh\0"[..]));
        let new = with(&shared, &[(CASH, "Dosh")]);
        assert_eq!((new.len(), &texts(&new)[0].1[..], &texts(&new)[1].1[..]), (STEP, "Cash", "Dosh"));
    }

    #[test]
    fn new_labels() {
        let labels = ["MY_MOD_TITLE", "MY_MOD_HELP", "MY_MOD_DONE"].map(joaat);
        let new = with(&table(), &[(CASH, "Money"), (labels[0], "one"), (labels[1], "two"), (labels[2], "three")]);
        let all: HashMap<u32, String> = texts(&new).into_iter().collect();
        assert_eq!([CASH, labels[0], labels[1], labels[2]].map(|label| &all[&label][..]), ["Money", "one", "two", "three"]);
        let read = Table::read(&new).unwrap().unwrap();
        let map = read.map.of(&new);
        assert_eq!([CASH, labels[0], labels[1], labels[2], 7].map(|label| find(map, label)), [Some(0), Some(1), Some(2), Some(3), None]);
        assert_eq!(new[read.root.unwrap().at + 4], 4);
        assert_eq!(with(&new, &[(labels[0], "one")]), new);

        let many: Vec<(u32, &str)> = (0..14).map(|number| (1000 + number, "x")).collect();
        assert_eq!(texts(&with(&table(), &many[..13])).len(), 14);
        assert!(apply(&table(), &many.iter().map(|(label, text)| (*label, text.to_string())).collect::<Vec<_>>()).unwrap_err().to_string().contains("room for 14"));
    }

    /// The maps of all tables of the game are as they are made here, and take new labels.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn all_tables_of_the_game() {
        use rayon::prelude::*;
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let archives = ctx.archives(&folder).unwrap();
        // tables have a type of their own, or none
        let possible = |entry: &&nyxara_core::rpf::Entry| entry.size < 64 << 20 && ctx.ending(entry).is_none_or(|ending| ending.ends_with("ldbmt"));
        let files: Vec<_> = archives.iter().flat_map(|archive| archive.entries.iter().filter(possible).map(move |entry| (archive, entry))).collect();
        let counts = files.into_par_iter().filter_map(|(archive, entry)| {
            let contents = archive.read(&ctx.exe, entry).ok().filter(|contents| is_table(contents))?;
            labels_are_found(&contents, &format!("{}/{}", archive.label, ctx.name(entry)))
        });
        let (tables, labels) = counts.map(|labels| (1, labels)).reduce(|| (0, 0), |one, other| (one.0 + other.0, one.1 + other.1));
        println!("{tables} tables with {labels} labels");
        assert!(tables > 0);
    }

    /// Checks the map of a table, and that it takes new labels. Returns how many it has.
    fn labels_are_found(contents: &[u8], name: &str) -> Option<usize> {
        let table = Table::read(contents).ok()??;
        let map = table.map.of(contents);
        let groups: Vec<&[u8]> = map.chunks(GROUP).collect();
        let mut used = 0;
        for (number, group) in groups.iter().enumerate() {
            for (mark, place) in group[..IN_GROUP].iter().zip(values::<[u64; 2]>(&group[IN_GROUP..])).filter(|(mark, _)| **mark != EMPTY) {
                let label = place[0] as u32;
                assert_eq!(*mark, label as u8 & 0x7F, "{name}");
                // all groups before it are full
                assert!(way(map, label).take_while(|group| *group != number).all(|group| !groups[group][..IN_GROUP].contains(&EMPTY)), "{name}");
                assert!(find(map, label).is_some(), "{name}");
                used += 1;
            }
        }
        assert_eq!(Resource::new(contents, 0).get::<[u32; 2]>(table.root.unwrap().at).unwrap(), [groups.len() as u32, used], "{name}");
        if used as usize + 3 <= groups.len() * 14 {
            let labels = ["nyxara_a", "nyxara_b", "nyxara_c"].map(joaat);
            let new = with(contents, &labels.map(|label| (label, "new")));
            let read = Table::read(&new).unwrap().unwrap();
            assert!(labels.iter().all(|label| find(read.map.of(&new), *label).is_some()), "{name}");
            let after: HashMap<u32, String> = texts(&new).into_iter().collect();
            let before = texts(contents);
            assert!(after.len() == before.len() + 3 && before.iter().all(|(label, text)| after[label] == *text), "{name}");
        }
        Some(used as usize)
    }
}
