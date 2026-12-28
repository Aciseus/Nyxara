//! Changes that several mods make to the same text file of the game, put together.
//!
//! XML files (.xml, .meta) and INI files are compared value by value. Where the original file is there, it shows who really changed
//! something: a mod that only brings an untouched copy of a value never wins against one that changed it. When two mods change the same
//! value differently, the later mod wins and the clash is told.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk;
use std::collections::{BTreeSet, HashMap, HashSet};

const MOST_BYTES: usize = 32 << 20;
const NAMES: [&str; 7] = ["modelName", "handlingName", "Name", "name", "id", "key", "Item"];

/// These files cannot be put together.
#[derive(Debug)]
pub struct MergeError(pub String);

impl std::fmt::Display for MergeError {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "{}", self.0)
    }
}

impl std::error::Error for MergeError {}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    pub data: Vec<u8>,
    pub clashes: Vec<String>,
}

fn is_xml(rel: &str) -> bool {
    matches!(disk::ending(rel).as_str(), ".xml" | ".meta")
}

pub fn can_merge(rel: &str) -> bool {
    is_xml(rel) || matches!(disk::ending(rel).as_str(), ".ini" | ".cfg")
}

/// `versions`: name of the mod and its file, in load order.
pub fn merge_files(rel: &str, versions: &[(&str, &[u8])], base: Option<&[u8]>) -> Result<Merged> {
    let done = || {
        if !can_merge(rel) || versions.len() < 2 {
            bail!("{rel} cannot be merged");
        }
        if versions.iter().any(|(_, data)| data.len() > MOST_BYTES) {
            bail!("{rel} is too large to merge");
        }
        let mut merged = if is_xml(rel) { merge_xml(rel, versions, base) } else { merge_ini(rel, versions, base) }?;
        let mut told = HashSet::new();
        merged.clashes.retain(|clash| told.insert(clash.clone()));
        Ok(merged)
    };
    done().map_err(|error: nyxara_core::error::Error| MergeError(error.to_string()).into())
}

/// One of two values. The later mod wins when both really changed it.
fn pick<T: PartialEq>(old: Option<&T>, first: T, second: T, place: impl Fn() -> String, clashes: &mut Vec<String>) -> T {
    if first == second || Some(&second) == old {
        return first;
    }
    if Some(&first) != old {
        clashes.push(place());
    }
    second
}

/// The keys of both, each once, in the order they come.
fn both<'a, K: std::hash::Hash + Eq, V>(first: &'a IndexMap<K, V>, second: &'a IndexMap<K, V>) -> Vec<&'a K> {
    first.keys().chain(second.keys().filter(|key| !first.contains_key(*key))).collect()
}

// ------------------------------------------------------------ XML
#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    tag: String,
    values: IndexMap<String, String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn of(node: roxmltree::Node) -> Self {
        Self {
            tag: node.tag_name().name().into(), values: node.attributes().map(|one| (one.name().into(), one.value().into())).collect(),
            text: node.first_child().filter(|one| one.is_text()).and_then(|one| one.text()).unwrap_or("").trim().into(),
            children: node.children().filter(|one| one.is_element()).map(Node::of).collect(),
        }
    }

    fn read(rel: &str, name: &str, data: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)).map_err(|_| anyhow!("{rel} from {name} is not a plain UTF-8 XML file"))?;
        // Entity definitions can grow without limit or read files of this computer. The game's files have none.
        let head = text.to_uppercase();
        if head.contains("<!DOCTYPE") || head.contains("<!ENTITY") || text.contains('\0') {
            bail!("{rel} from {name} is not a plain UTF-8 XML file");
        }
        let read = roxmltree::Document::parse(text).map_err(|error| anyhow!("{rel} from {name} is not valid XML: {error}"))?;
        Ok(Self::of(read.root_element()))
    }

    /// What it says, whatever order its values have. Two nodes that say the same are the same.
    fn canon(&self) -> String {
        let (values, children): (BTreeSet<_>, Vec<_>) = (self.values.iter().collect(), self.children.iter().map(Node::canon).collect());
        format!("{:?}", (&self.tag, &self.text, values, children))
    }

    /// The name that tells it from others of its kind.
    fn identity(&self) -> Option<&str> {
        NAMES.iter().find_map(|name| self.values.get(*name).map(String::as_str).filter(|value| !value.is_empty())
            .or_else(|| self.children.iter().find(|child| child.tag == *name).filter(|child| child.children.is_empty() && !child.text.is_empty()).map(|child| child.text.as_str())))
    }

    fn write(&self, out: &mut String, level: usize) {
        let (pad, safe) = ("  ".repeat(level), |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
        out.push_str(&format!("{pad}<{}", self.tag));
        for (name, value) in &self.values {
            let value = safe(value).replace('"', "&quot;").replace('\r', "&#13;").replace('\n', "&#10;").replace('\t', "&#09;");
            out.push_str(&format!(" {name}=\"{value}\""));
        }
        if self.children.is_empty() {
            out.push_str(&if self.text.is_empty() { " />\n".into() } else { format!(">{}</{}>\n", safe(&self.text), self.tag) });
            return;
        }
        out.push_str(&format!(">{}\n", safe(&self.text)));
        self.children.iter().for_each(|child| child.write(out, level + 1));
        out.push_str(&format!("{pad}</{}>\n", self.tag));
    }
}

/// What a child is known by: its tag, its name if it is one of a list, and how many of the same came before it.
type Key = (String, Option<String>, usize);

/// Match children between versions: by tag if there is one of it, then by name, then by what they say.
fn keyed<'a>(parents: &[&'a Node]) -> (Vec<IndexMap<Key, &'a Node>>, HashSet<String>) {
    let mut kinds: HashMap<&str, Vec<Vec<&Node>>> = HashMap::new();
    for (at, parent) in parents.iter().enumerate() {
        for child in &parent.children {
            kinds.entry(&child.tag).or_insert_with(|| vec![Vec::new(); parents.len()])[at].push(child);
        }
    }
    let (mut lists, mut named) = (HashSet::new(), HashSet::new());
    for (tag, all) in &kinds {
        let names: Vec<Option<&str>> = all.iter().flatten().map(|child| child.identity()).collect();
        let (known, different) = (names.iter().all(Option::is_some), names.iter().collect::<HashSet<_>>().len() > 1);
        // One in each file still is a list when they are different things, such as two mods that each bring a file with only their own car.
        if all.iter().any(|one| one.len() > 1) || known && different {
            lists.insert(tag.to_string());
            if known { named.insert(tag.to_string()); }
        }
    }
    let tables = parents.iter().map(|parent| {
        let (mut table, mut seen) = (IndexMap::new(), HashMap::<(String, Option<String>), usize>::new());
        for child in &parent.children {
            let name = if !lists.contains(&child.tag) { None } else if named.contains(&child.tag) { child.identity().map(String::from) } else { Some(child.canon()) };
            let count = seen.entry((child.tag.clone(), name.clone())).or_default();
            *count += 1;
            table.insert((child.tag.clone(), name, *count), child);
        }
        table
    }).collect();
    (tables, named)
}

fn merge_node(base: Option<&Node>, first: &Node, second: &Node, path: &str, clashes: &mut Vec<String>) -> Node {
    let (one, two) = (first.canon(), second.canon());
    if one == two {
        return first.clone();
    }
    if let Some(old) = base.map(Node::canon) {
        if one == old { return second.clone(); }
        if two == old { return first.clone(); }
    }
    let mut out = Node { tag: first.tag.clone(), ..Default::default() };
    for name in both(&first.values, &second.values) {
        let value = match (first.values.get(name), second.values.get(name)) {
            (Some(one), Some(two)) => pick(base.and_then(|base| base.values.get(name)), one.clone(), two.clone(), || format!("{path}@{name}"), clashes),
            (one, two) => one.or(two).cloned().unwrap_or_default(),
        };
        out.values.insert(name.clone(), value);
    }
    let empty = String::new();
    out.text = pick(Some(base.map_or(&empty, |base| &base.text)), first.text.clone(), second.text.clone(), || path.into(), clashes);
    let parents: Vec<&Node> = base.into_iter().chain([first, second]).collect();
    let (mut tables, named) = keyed(&parents);
    let (right, left) = (tables.pop().unwrap_or_default(), tables.pop().unwrap_or_default());
    let old = tables.pop().unwrap_or_default();
    for key in both(&left, &right) {
        let place = match &key.1 {
            Some(name) if named.contains(&key.0) => format!("{path}/{}[{name}]", key.0),
            _ => format!("{path}/{}", key.0),
        };
        match (left.get(key), right.get(key), old.get(key)) {
            (Some(one), Some(two), before) => out.children.push(merge_node(before.copied(), one, two, &place, clashes)),
            (one, two, before) => {
                let Some(kept) = one.or(two) else { continue };
                match before {
                    None => {}                           // one mod added it
                    Some(before) if before.canon() == kept.canon() => continue,      // one mod took it away
                    Some(_) => clashes.push(place),      // one mod changed it, the other took it away
                }
                out.children.push((*kept).clone());
            }
        }
    }
    out
}

fn merge_xml(rel: &str, versions: &[(&str, &[u8])], base: Option<&[u8]>) -> Result<Merged> {
    let original = base.filter(|data| !data.is_empty()).map(|data| Node::read(rel, "the game", data)).transpose()?;
    let (mut merged, mut clashes) = (Node::read(rel, versions[0].0, versions[0].1)?, Vec::new());
    for (name, data) in &versions[1..] {
        let other = Node::read(rel, name, data)?;
        if other.tag != merged.tag {
            bail!("{rel} from {name} has a different structure");
        }
        let tag = merged.tag.clone();
        merged = merge_node(original.as_ref(), &merged, &other, &tag, &mut clashes);
    }
    let mut out = String::from("<?xml version='1.0' encoding='utf-8'?>\n");
    merged.write(&mut out, 0);
    Ok(Merged { data: out.into_bytes(), clashes })
}

// ------------------------------------------------------------ INI
/// {section: {key: value}}. What stands above the first section is in the one called "", and a key alone has no value.
type Ini = IndexMap<String, IndexMap<String, Option<String>>>;

fn read_ini(rel: &str, name: &str, data: &[u8]) -> Result<Ini> {
    let text = std::str::from_utf8(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)).map_err(|_| anyhow!("{rel} from {name} is not a readable INI file"))?;
    let (mut found, mut section, mut last) = (Ini::from([(String::new(), IndexMap::new())]), String::new(), None::<String>);
    for line in text.lines() {
        let short = line.trim();
        if short.is_empty() || [";", "#", "//"].iter().any(|mark| short.starts_with(mark)) {
            continue;
        }
        if let (true, Some(key)) = (line.starts_with([' ', '\t']), &last) {      // goes on with the value of the line before
            if let Some(value) = found[&section].get_mut(key).and_then(Option::as_mut) {
                value.push('\n');
                value.push_str(short);
                continue;
            }
        }
        if let Some((name, _)) = short.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            section = name.into();
            found.entry(section.clone()).or_default();
            last = None;
            continue;
        }
        let (key, value) = short.split_once('=').map_or((short, None), |(key, value)| (key.trim(), Some(value.trim().to_string())));
        last = Some(key.into());
        found[&section].insert(key.into(), value);
    }
    Ok(found)
}

fn merge_ini(rel: &str, versions: &[(&str, &[u8])], base: Option<&[u8]>) -> Result<Merged> {
    let original = base.filter(|data| !data.is_empty()).map(|data| read_ini(rel, "the game", data)).transpose()?.unwrap_or_default();
    let (mut merged, mut clashes, none) = (read_ini(rel, versions[0].0, versions[0].1)?, Vec::new(), IndexMap::new());
    for (name, data) in &versions[1..] {
        let other = read_ini(rel, name, data)?;
        let mut result = Ini::new();
        for section in both(&merged, &other) {
            let [one, two, old] = [&merged, &other, &original].map(|all| all.get(section).unwrap_or(&none));
            let mut values = IndexMap::new();
            for key in both(one, two) {
                let place = || if section.is_empty() { key.clone() } else { format!("[{section}] {key}") };
                match (one.get(key), two.get(key), old.get(key)) {
                    (Some(first), Some(second), before) => { values.insert(key.clone(), pick(before, first.clone(), second.clone(), place, &mut clashes)); }
                    (first, second, before) => {
                        let Some(kept) = first.or(second).filter(|kept| before != Some(kept)) else { continue };
                        if before.is_some() { clashes.push(place()); }
                        values.insert(key.clone(), kept.clone());
                    }
                }
            }
            result.insert(section.clone(), values);
        }
        merged = result;
    }
    let mut out = String::new();
    for (section, values) in &merged {
        if !section.is_empty() { out.push_str(&format!("[{section}]\n")); }
        for (key, value) in values {
            out.push_str(&value.as_ref().map_or_else(|| format!("{key}\n"), |value| format!("{key}={}\n", value.replace('\n', "\n\t"))));
        }
        if !values.is_empty() || !section.is_empty() { out.push('\n'); }
    }
    Ok(Merged { data: out.into_bytes(), clashes })
}
