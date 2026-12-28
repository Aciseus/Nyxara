//! Game data: vehicles, weapons, maps, shops and the like, which the game's tools compile from XML. A file of it
//! carries its own schema, so that it can be read, shown as XML and changed without knowing what it is about.
//!
//! It comes in three forms, which `Layout` makes one of:
//! - a `PSIN` file: sections with a four-letter name and a length (counted with its 8 bytes, highest byte first).
//!   `PSIN` holds the blocks of values, `LSCH` the classes, `LENM` the choices, `LRSC` the link to the root;
//! - an older `PSIN` file, whose numbers have their highest byte first: `PMAP` lists the blocks, `PSCH` classes and
//!   choices. The game turns its kinds of members into the newer ones (`newer`), and so does this;
//! - a resource: the same as the game holds it in memory, `0DRP` at 0x10.
//!
//! A link is 64 bits: a block's number from 1 (20 bits) and a place in it (36 bits). 0 in these bits leads nowhere.

mod document;
mod edit;
mod grow;
mod json;
mod record;
mod tree;
mod value;
mod xml;

pub use edit::{apply, Unlike};
pub use json::{named, to_json};
pub use record::Record;
pub use xml::{in_words, to_xml};

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::{value, Resource};
use std::collections::HashMap;
use std::ops::Range;

/// The word a 32-bit hash is made of, if it is known.
pub type Words<'a> = &'a dyn Fn(u32) -> Option<String>;

/// For XML that is only written back: no words are known.
pub fn no_words(_: u32) -> Option<String> {
    None
}

/// The kinds of members that hold others; all kinds of plain values are in `value.rs`.
mod kind {
    /// A record inside of this one.
    pub const RECORD: u8 = 5;
    /// A link to a record.
    pub const LINK: u8 = 7;
    /// A fixed number of items, in place.
    pub const FIXED: u8 = 80;
    /// A link to items, then their number in 16 bits.
    pub const LIST: u8 = 82;
    /// The number of items in 32 bits, then the link to them.
    pub const LONG_LIST: u8 = 92;
    /// A list of pairs, after 8 bytes of its own.
    pub const MAP: u8 = 113;

    // the rest is shown as bytes in XML, and read only for JSON (`json.rs`)
    /// Room for a fixed number of items, then how many of them there are.
    pub const PARTLY: u8 = 83;
    /// A link to items, then their number in 32 bits.
    pub const BIG_LIST: u8 = 86;
    /// The long hash of a name.
    pub const LONG_NAME: [u8; 2] = [8, 79];
    /// The hash of a name in a list of names of its own.
    pub const OWN_NAME: u8 = 77;
    /// A link to a text that ends with 0.
    pub const TEXT: u8 = 66;
    /// A text of up to 15 bytes in place, with its length in the last one, or a link to a longer one and its length.
    pub const SHORT_TEXT: u8 = 68;
    /// Bits in numbers of 1, 2, 4 and 8 bytes: each is a choice that can be made beside the others.
    pub const FLAGS: [u8; 4] = [99, 100, 101, 104];
}

/// The name of the members that say what a list's items are.
const ITEM: u32 = 0x100;

/// How many bytes a value takes that only JSON has a form for; `bits` is how many flags there are, 0 for 256.
fn special(kind: u8, bits: u16) -> Option<usize> {
    match kind {
        kind::OWN_NAME => Some(4),
        kind::TEXT => Some(8),
        kind::SHORT_TEXT => Some(16),
        _ if kind::LONG_NAME.contains(&kind) => Some(8),
        _ => kind::FLAGS.iter().position(|flags| *flags == kind).map(|power| {
            let bits = if bits == 0 { 256 } else { bits as usize };
            bits.div_ceil(8 << power) << power
        }),
    }
}

#[derive(Clone, Copy)]
struct Member {
    name: u32,
    at: usize,
    kind: u8,
    /// Of a list: which member of the class says what its items are.
    item: u16,
    /// Of a record its class, of a choice the list of choices, of a fixed list the number of items.
    detail: u32,
    /// How many bytes there are up to the next member.
    room: usize,
}

impl Member {
    fn read(bytes: &[u8; 16]) -> Member {
        let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|byte| bytes[at + byte]));
        Member { name: word(0), at: word(4) as usize, kind: bytes[8], item: u16::from_le_bytes([bytes[10], bytes[11]]), detail: word(12), room: 0 }
    }
}

struct Class {
    name: u32,
    size: usize,
    members: Vec<Member>,
}

impl Class {
    fn new(name: u32, size: u32, mut members: Vec<Member>) -> Class {
        let size = size as usize;
        let mut places: Vec<usize> = members.iter().filter(|member| member.name != ITEM).map(|member| member.at).collect();
        places.sort_unstable();
        for member in &mut members {
            let next = places.get(places.partition_point(|place| *place <= member.at)).copied().unwrap_or(size);
            member.room = next.saturating_sub(member.at);
        }
        Class { name, size, members }
    }
}

/// The words a member can be, each with its number.
struct Choices {
    name: u32,
    list: Vec<(i64, u32)>,
}

#[derive(Clone, Copy)]
struct Block {
    class: u32,
    at: usize,
    length: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    File,
    Older,
    Resource,
}

/// A place that a link leads to.
struct Target {
    class: u32,
    /// Counted from 0.
    block: usize,
    at: usize,
    end: usize,
}

struct Root {
    class: u32,
    at: usize,
    /// As links count it, from 1.
    block: usize,
}

/// A file of game data and where in it everything is.
pub struct Layout<'a> {
    bytes: &'a [u8],
    /// The length of a resource's first block.
    first: usize,
    form: Form,
    classes: Vec<Class>,
    class_of: HashMap<u32, usize>,
    choices: Vec<Choices>,
    choices_of: HashMap<u32, usize>,
    blocks: Vec<Block>,
    /// Where the list of blocks is.
    table: usize,
    root: Option<Root>,
}

/// Whether these are the contents of a resource with game data (texts are such too, see `texttable.rs`).
pub fn is_resource(bytes: &[u8]) -> bool {
    !bytes.starts_with(b"PSIN") && bytes.get(0x10..0x14) == Some(b"0DRP")
}

fn high<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N]> {
    let mut number: [u8; N] = value(bytes, at).context("the file ends in the middle of its schema")?;
    number.reverse();
    Ok(number)
}

fn high16(bytes: &[u8], at: usize) -> Result<usize> {
    high(bytes, at).map(|number| u16::from_le_bytes(number) as usize)
}

fn high32(bytes: &[u8], at: usize) -> Result<u32> {
    high(bytes, at).map(u32::from_le_bytes)
}

/// Where each section is, its own 8 bytes included.
fn sections(bytes: &[u8]) -> HashMap<[u8; 4], Range<usize>> {
    let mut found = HashMap::new();
    let mut at = 0;
    while let (Some(name), Ok(length)) = (value::<[u8; 4]>(bytes, at), high32(bytes, at + 4)) {
        let end = at + length as usize;
        if length < 8 || end > bytes.len() {
            break;
        }
        found.insert(name, at..end);
        at = end;
    }
    found
}

/// The rows of `width` bytes at the start of a section, as long as each has the `mark` at `marked` that its writer
/// leaves in place of an address.
fn marked_rows(bytes: &[u8], width: usize, marked: usize, mark: u8) -> Vec<&[u8]> {
    bytes.chunks_exact(width).take_while(|row| row[marked..marked + 8] == [mark; 8]).collect()
}

/// What the game makes of an older kind of member, `sub` being its second number. 0 where it makes nothing of it.
fn newer(kind: u8, sub: u8) -> u8 {
    const SIMPLE: [u8; 41] = [
        1, 16, 17, 18, 19, 20, 21, 33, 0, 0, 0, 0, 0, 0, 0, 0, 0, 54, 56, 49, 51, 52, 53, 54, 56, 34, 2, 3, 22, 23, 32, 22, 23, 35, 8, 48, 52, 57,
        0, 13, 50,
    ];
    let (list, number): (&[u8], u8) = match kind {
        11 => (&[64, 66, 66, 68, 69, 71, 73, 74, 74, 74, 75, 77, 77, 78, 79, 79], sub),
        12 => (&[5, 7, 7, 7, 7, 12, 10], sub),
        13 => (&[82, 83, 80, 88, 80, 86, 90, 90, 90, 0, 92, 84, 94], sub),
        14 => (&[105, 98, 97, 96], sub),
        15 => (&[101, 100, 99, 103, 104], sub),
        16 => (&[0, 113, 115, 117], sub),
        38 => (&[118, 119], sub),
        200.. => (&[68, 73, 92, 82, 115, 117, 113], kind - 200),
        _ => (&SIMPLE, kind),
    };
    list.get(number as usize).copied().unwrap_or(0)
}

impl<'a> Layout<'a> {
    /// The contents of a resource, `first` being the length of its first block.
    pub fn open(bytes: &'a [u8], first: usize) -> Result<Layout<'a>> {
        ensure!(is_resource(bytes), "this resource holds no game data");
        Layout::resource(bytes, first)
    }

    /// A file of any of the forms.
    pub fn any(bytes: &'a [u8], first: usize) -> Result<Layout<'a>> {
        Layout::read(bytes, first)?.context("this file has no schema for its data")
    }

    /// The same; None for a `PSIN` file without a schema.
    fn read(bytes: &'a [u8], first: usize) -> Result<Option<Layout<'a>>> {
        if is_resource(bytes) {
            return Layout::resource(bytes, first).map(Some);
        }
        ensure!(bytes.starts_with(b"PSIN"), "this is no game data (PSIN)");
        let sections = sections(bytes);
        if sections.contains_key(b"LSCH") {
            return Layout::file(bytes, &sections).map(Some);
        }
        match (sections.get(b"PMAP"), sections.get(b"PSCH")) {
            (Some(map), Some(schema)) if sections.contains_key(b"PSIN") => Layout::older(bytes, map.start, schema.start).map(Some),
            _ => Ok(None),
        }
    }

    fn new(bytes: &'a [u8], first: usize, form: Form, table: usize, (classes, choices): (Vec<Class>, Vec<Choices>), blocks: Vec<Block>) -> Layout<'a> {
        let class_of = classes.iter().enumerate().map(|(number, class)| (class.name, number)).collect();
        let choices_of = choices.iter().enumerate().map(|(number, choices)| (choices.name, number)).collect();
        Layout { bytes, first, form, classes, class_of, choices, choices_of, blocks, table, root: None }
    }

    /// The layout with the root that `link` leads to: none if it is a document, which `document.rs` reads.
    fn rooted(mut self, link: u64) -> Result<Layout<'a>> {
        let target = self.follow(link).context("the link to the root")?;
        self.root = target.filter(|target| target.class != document::CLASS && self.class(target.class).is_some()).map(|target| Root { class: target.class, at: target.at, block: target.block + 1 });
        Ok(self)
    }

    fn file(bytes: &'a [u8], sections: &HashMap<[u8; 4], Range<usize>>) -> Result<Layout<'a>> {
        const SHORT: &str = "the file ends in the middle of its schema";
        let inside = |name: &[u8; 4]| sections.get(name).map_or(&[][..], |range| &bytes[range.start + 8..range.end]);

        // all heads, then the members of all classes in the same order
        let schema = inside(b"LSCH");
        let heads = marked_rows(schema, 32, 16, 0xAA);
        let mut members = schema[32 * heads.len()..].chunks_exact(16).map(|row| Member::read(row.try_into().unwrap()));
        let mut classes = Vec::with_capacity(heads.len());
        for head in heads {
            let [name, size] = [0, 24].map(|at| value::<u32>(head, at).unwrap());
            let count = u16::from_le_bytes([head[30], head[31]]) as usize;
            let own: Vec<Member> = members.by_ref().take(count).collect();
            ensure!(own.len() == count, SHORT);
            classes.push(Class::new(name, size, own));
        }

        let choices = inside(b"LENM");
        let heads = marked_rows(choices, 24, 8, 0xEE);
        let mut numbers = choices[24 * heads.len()..].chunks_exact(16).map(|row| (value(row, 0).unwrap(), value(row, 8).unwrap()));
        let choices = heads.iter().map(|head| Choices { name: value(head, 0).unwrap(), list: numbers.by_ref().take(value::<u32>(head, 16).unwrap() as usize).collect() }).collect();

        // the list of blocks, then the blocks, each on a multiple of 16
        let heads = marked_rows(&bytes[8..], 16, 8, 0xAA);
        let mut at = 8 + 16 * heads.len();
        let mut blocks = Vec::with_capacity(heads.len());
        for head in heads {
            let block = Block { class: value(head, 0).unwrap(), at: at.next_multiple_of(16), length: value::<u32>(head, 4).unwrap() as usize };
            at = block.at + block.length;
            ensure!(at <= bytes.len(), "the file ends in the middle of its blocks");
            blocks.push(block);
        }

        let layout = Layout::new(bytes, 0, Form::File, 8, (classes, choices), blocks);
        match value(inside(b"LRSC"), 0x10) {
            Some(link) => layout.rooted(link),
            None => Ok(layout),
        }
    }

    /// `map` and `schema` are where the sections `PMAP` and `PSCH` start.
    fn older(bytes: &'a [u8], map: usize, schema: usize) -> Result<Layout<'a>> {
        // u32 root's block, u16 blocks at 0x10; from 0x18 16 bytes a block: class, place, nothing, length
        let mut blocks = Vec::new();
        for row in (0..high16(bytes, map + 0x10)?).map(|number| map + 0x18 + 16 * number) {
            let class = match high32(bytes, row)? {
                // a plain value, not a class
                12 => 66,
                11 | 13..=16 => 0,
                plain @ 0..=0xFF => newer(plain as u8, 0) as u32,
                class => class,
            };
            let block = Block { class, at: high32(bytes, row + 4)? as usize, length: high32(bytes, row + 12)? as usize };
            ensure!(block.at + block.length <= bytes.len(), "the file ends in the middle of its blocks");
            blocks.push(block);
        }

        let (mut classes, mut choices) = (Vec::new(), Vec::new());
        for row in (0..high32(bytes, schema + 8)? as usize).map(|number| schema + 12 + 8 * number) {
            let (name, at) = (high32(bytes, row)?, schema + high32(bytes, row + 4)? as usize);
            let count = high16(bytes, at + 2)?;
            match value::<u8>(bytes, at) {
                Some(0) => {
                    let members = (0..count).map(|number| Layout::older_member(bytes, at + 12 + 12 * number)).collect::<Result<_>>()?;
                    classes.push(Class::new(name, high32(bytes, at + 4)?, members));
                }
                Some(1) => {
                    let list = (0..count).map(|number| at + 4 + 16 * number).map(|at| Ok((i64::from_le_bytes(high(bytes, at + 8)?), high32(bytes, at)?))).collect::<Result<_>>()?;
                    choices.push(Choices { name, list });
                }
                other => bail!("the schema has an element of an unknown sort ({other:?})"),
            }
        }

        let layout = Layout::new(bytes, 0, Form::Older, map + 0x18, (classes, choices), blocks);
        let link = layout.link(map + 8)?;
        layout.rooted(link)
    }

    /// u32 name, u8 kind, u8 second number (its top 2 bits belong to the place), u16 place, then what it refers to.
    fn older_member(bytes: &[u8], at: usize) -> Result<Member> {
        let [old, sub] = value::<[u8; 2]>(bytes, at + 4).context("the file ends in the middle of its schema")?;
        let kind = newer(old, sub & 0x3F);
        let (left, right) = (high16(bytes, at + 8)?, high16(bytes, at + 10)?);
        let (item, detail) = match kind {
            64..=79 | 128..=143 => (0, left as u32),
            80..=95 => (right as u16 & 0xFFF, left as u32),
            99..=104 => (left as u16, 0),
            112..=127 => (0, left as u32 | (right as u32) << 16),
            _ => (0, high32(bytes, at + 8)?),
        };
        Ok(Member { name: high32(bytes, at)?, at: high16(bytes, at + 6)? | (sub as usize >> 6) << 16, kind, item, detail, room: 0 })
    }

    /// The head of a resource: link to the root at 0x20, addresses of classes, choices and blocks from 0x28, their
    /// numbers from 0x48.
    fn resource(bytes: &'a [u8], first: usize) -> Result<Layout<'a>> {
        let resource = Resource::new(bytes, first);
        // every row of every table has bytes of its own: a number that asks for more is wrong
        let mut left = bytes.len();
        let mut rows = |address: usize, count: usize, width: usize| -> Result<std::slice::ChunksExact<'a, u8>> {
            let length = count * width;
            left = left.checked_sub(length).with_context(|| format!("{count} rows at 0x{address:X} are more than this file can hold"))?;
            let table = if count == 0 { &[][..] } else { resource.part(resource.target(address)?, length)? };
            Ok(table.chunks_exact(width))
        };
        let place = |row: &[u8]| row.as_ptr() as usize - bytes.as_ptr() as usize;
        let [class_count, choices_count, block_count] = resource.get::<[u16; 3]>(0x48)?.map(usize::from);

        let mut classes = Vec::with_capacity(class_count);
        for row in rows(0x28, class_count, 32)? {
            let count = u16::from_le_bytes([row[30], row[31]]) as usize;
            let members = rows(place(row) + 16, count, 16)?.map(|row| Member::read(row.try_into().unwrap())).collect();
            classes.push(Class::new(value(row, 0).unwrap(), value(row, 24).unwrap(), members));
        }
        let mut choices = Vec::with_capacity(choices_count);
        for row in rows(0x30, choices_count, 24)? {
            let list = rows(place(row) + 8, value::<u32>(row, 16).unwrap() as usize, 16)?.map(|row| (value(row, 0).unwrap(), value(row, 8).unwrap())).collect();
            choices.push(Choices { name: value(row, 0).unwrap(), list });
        }
        let mut blocks = Vec::with_capacity(block_count);
        for row in rows(0x38, block_count, 16)? {
            let length = value::<u32>(row, 4).unwrap() as usize;
            let at = if length == 0 { 0 } else { resource.target(place(row) + 8)? };
            resource.part(at, length).context("a block of the resource")?;
            blocks.push(Block { class: value(row, 0).unwrap(), at, length });
        }
        let table = if block_count == 0 { 0 } else { resource.target(0x38)? };
        Layout::new(bytes, first, Form::Resource, table, (classes, choices), blocks).rooted(resource.get(0x20)?)
    }

    fn class(&self, name: u32) -> Option<&Class> {
        self.class_of.get(&name).map(|number| &self.classes[*number])
    }

    /// The number of `width` bytes at `at`.
    fn number(&self, at: usize, width: usize) -> Result<u64> {
        let bytes = at.checked_add(width).and_then(|end| self.bytes.get(at..end)).context("the file ends in the middle of a value")?;
        let add = |number: u64, byte: &u8| number << 8 | *byte as u64;
        Ok(if self.form == Form::Older { bytes.iter().fold(0, add) } else { bytes.iter().rev().fold(0, add) })
    }

    /// The link at `at`. Of the older form the game turns round the first half only.
    fn link(&self, at: usize) -> Result<u64> {
        if self.form != Form::Older {
            return self.number(at, 8);
        }
        let rest: u32 = value(self.bytes, at + 4).context("the file ends in the middle of a link")?;
        Ok(self.number(at, 4)? | (rest as u64) << 32)
    }

    fn follow(&self, link: u64) -> Result<Option<Target>> {
        if link & (1 << 56) - 1 == 0 {
            return Ok(None);
        }
        let (number, offset) = ((link & 0xF_FFFF) as usize, (link >> 20) as usize & 0xF_FFFF_FFFF);
        let block = number.wrapping_sub(1);
        let &Block { class, at, length } = self.blocks.get(block).with_context(|| format!("a link leads to block {number} of {}", self.blocks.len()))?;
        ensure!(offset <= length, "a link leads behind the end of block {number}");
        Ok(Some(Target { class, block, at: at + offset, end: at + length }))
    }

    fn list_of(&self, name: u32) -> &[(i64, u32)] {
        self.choices_of.get(&name).map_or(&[], |number| &self.choices[*number].list)
    }
}

/// The hashes in a file of game data: those of classes, members and choices (true), and the names that are values (false).
pub fn hashes(bytes: &[u8], first: usize) -> Result<Vec<(u32, bool)>> {
    let Some(layout) = Layout::read(bytes, first)? else { return Ok(Vec::new()) };
    let mut all: Vec<(u32, bool)> = Vec::new();
    for class in &layout.classes {
        all.push((class.name, true));
        all.extend(class.members.iter().filter(|member| member.name != ITEM).map(|member| (member.name, true)));
    }
    for choices in &layout.choices {
        all.push((choices.name, true));
        all.extend(choices.list.iter().map(|choice| (choice.1, true)));
    }
    fn values(layout: &Layout, part: &tree::Part, all: &mut Vec<(u32, bool)>) {
        match &part.what {
            tree::What::Value(slot) if slot.shape == value::Shape::Name => all.extend(layout.slot(slot).first_chunk().map(|hash| (u32::from_le_bytes(*hash), false))),
            tree::What::Record { parts, .. } | tree::What::List { items: parts, .. } => parts.iter().for_each(|part| values(layout, part, all)),
            _ => {}
        }
    }
    if let Ok(Some((root, _))) = layout.tree() { values(&layout, &root, &mut all); }
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// For reading known classes directly, without XML: the many files of the map and the like. What cannot be read is None.
impl<'a> Layout<'a> {
    /// Where in the class `class` its member `name` is.
    pub fn place(&self, class: u32, name: u32) -> Option<usize> {
        self.class(class)?.members.iter().find(|member| member.name == name).map(|member| member.at)
    }

    /// Whether the class has a member of this kind at `at`.
    pub fn has(&self, class: u32, at: u32, kind: u8) -> bool {
        self.class(class).is_some_and(|class| class.members.iter().any(|member| (member.at, member.kind) == (at as usize, kind)))
    }

    /// The record that the member `name` of another record is: its class, and what follows from its start.
    pub fn inner<'b>(&self, class: u32, record: &'b [u8], name: u32) -> Option<(u32, &'b [u8])> {
        let member = self.class(class)?.members.iter().find(|member| (member.name, member.kind) == (name, kind::RECORD))?;
        Some((member.detail, record.get(member.at..)?))
    }

    /// The classes that have all of these members.
    pub fn classes_with<'l>(&'l self, names: &'l [u32]) -> impl Iterator<Item = u32> + 'l {
        let has = |class: &Class, name: &u32| class.members.iter().any(|member| member.name == *name);
        self.classes.iter().filter(move |class| names.iter().all(|name| has(class, name))).map(|class| class.name)
    }

    pub fn size(&self, class: u32) -> Option<usize> {
        self.class(class).map(|class| class.size)
    }

    /// The class of the root and what follows from its start in its block.
    pub fn root(&self) -> Option<(u32, &'a [u8])> {
        let root = self.root.as_ref()?;
        let block = self.blocks[root.block - 1];
        Some((root.class, &self.bytes[root.at..block.at + block.length]))
    }

    /// The class that `link` leads to, and what follows from there in its block.
    pub fn resolve(&self, link: u64) -> Option<(u32, &'a [u8])> {
        let target = self.follow(link).ok()??;
        (target.at < target.end).then(|| (target.class, &self.bytes[target.at..target.end]))
    }

    /// The items of the list at `at` of a record, each `width` bytes long.
    pub fn array(&self, record: &[u8], at: usize, width: usize) -> Option<(u32, &'a [u8])> {
        let (link, [count, room]) = (value::<u64>(record, at)?, value::<[u16; 2]>(record, at + 8)?);
        if count == 0 || count > room {
            return None;
        }
        let (class, items) = self.resolve(link).or_else(|| {
            // some lead to the second block directly
            let place = Resource::new(self.bytes, self.first).locate(link).ok()??;
            (place >= self.first).then(|| (0, &self.bytes[place..]))
        })?;
        Some((class, items.get(..width.checked_mul(count as usize)?)?))
    }

    /// The same for a long list; for a member that can be either, too.
    pub fn list(&self, record: &[u8], at: usize, width: usize) -> &'a [u8] {
        let long = || {
            let [count, room] = value::<[u32; 2]>(record, at)?;
            let items = self.resolve(value(record, at + 8)?)?.1;
            (count > 0 && count <= room).then(|| items.get(..width.checked_mul(count as usize)?))?
        };
        long().or_else(|| self.array(record, at, width).map(|found| found.1)).unwrap_or(&[])
    }

    /// The records in the list that the member `name` of another record is, with their class, whichever way the list is kept.
    pub fn items<'b>(&self, class: u32, record: &'b [u8], name: u32) -> Vec<(u32, &'b [u8])>
    where
        'a: 'b,
    {
        let find = || {
            let class = self.class(class)?;
            let member = class.members.iter().find(|member| member.name == name)?;
            let item = class.members.get(member.item as usize).filter(|item| item.name == ITEM)?;
            let width = match item.kind {
                kind::RECORD => self.size(item.detail).filter(|size| *size > 0)?,
                kind::LINK => 8,
                _ => return None,
            };
            let bytes: &'b [u8] = match member.kind {
                kind::FIXED => record.get(member.at..)?.get(..width.checked_mul(member.detail as usize)?)?,
                kind::LIST | kind::LONG_LIST => self.list(record, member.at, width),
                _ => return None,
            };
            Some(bytes.chunks_exact(width).filter_map(|one| match item.kind {
                kind::RECORD => Some((item.detail, one)),
                _ => self.resolve(value(one, 0)?).map(|(class, bytes)| (class, bytes as &'b [u8])),
            }).collect())
        };
        find().unwrap_or_default()
    }

    /// The class of a map's pairs, how long one is, and the pairs.
    pub fn map(&self, record: &[u8], at: usize) -> Option<(u32, usize, &'a [u8])> {
        let (class, pairs) = self.resolve(value(record, at + 8)?)?;
        let width = self.size(class).filter(|size| *size > 0)?;
        Some((class, width, pairs.get(..value::<u16>(record, at + 16)? as usize * width)?))
    }

    /// Every record of a class, whatever leads to it.
    pub fn records(&self, class: u32) -> impl Iterator<Item = &'a [u8]> + '_ {
        let size = self.size(class).filter(|size| *size > 0).unwrap_or(usize::MAX);
        self.blocks.iter().filter(move |block| block.class == class).flat_map(move |block| self.bytes[block.at..block.at + block.length].chunks_exact(size))
    }
}

#[cfg(any(test, feature = "testing"))]
pub mod making;
#[cfg(test)]
mod tests;
