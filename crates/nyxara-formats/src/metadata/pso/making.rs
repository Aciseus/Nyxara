//! Makes files of game data for tests: the same data in each of the three forms.

use nyxara_formats::metadata::pso::{newer, ITEM};

#[derive(Clone, Debug)]
pub enum Put {
    Byte(u8),
    Short(u16),
    Word(u32),
    Float(f32),
    /// Block from 1, and a place in it.
    Link(u32, u32),
    /// The same bytes in every form.
    Raw(Vec<u8>),
}
use Put::*;

/// name, place, kind, which member the items are, detail
pub type Member = (u32, u32, u8, u16, u32);

#[derive(Clone, Default)]
pub struct Making {
    classes: Vec<(u32, u32, Vec<Member>)>,
    choices: Vec<(u32, Vec<(i64, u32)>)>,
    pub blocks: Vec<(u32, Vec<Put>)>,
}

/// A member that says what the items of a list are.
pub fn item(kind: u8, class: u32) -> Member {
    (ITEM, 0, kind, 0, class)
}

fn length(values: &[Put]) -> usize {
    values.iter().map(|value| match value { Byte(_) => 1, Short(_) => 2, Word(_) | Float(_) => 4, Link(..) => 8, Raw(bytes) => bytes.len() }).sum()
}

fn low(values: &[Put]) -> Vec<u8> {
    values.iter().flat_map(|value| match value {
        Byte(number) => vec![*number],
        Short(number) => number.to_le_bytes().to_vec(),
        Word(number) => number.to_le_bytes().to_vec(),
        Float(number) => number.to_le_bytes().to_vec(),
        Link(block, place) => (*block as u64 | (*place as u64) << 20).to_le_bytes().to_vec(),
        Raw(bytes) => bytes.clone(),
    }).collect()
}

fn high(values: &[Put]) -> Vec<u8> {
    values.iter().flat_map(|value| {
        let mut bytes = low(std::slice::from_ref(value));
        match value {
            Raw(_) => {}
            Link(..) => bytes[..4].reverse(),
            _ => bytes.reverse(),
        }
        bytes
    }).collect()
}

fn fill(out: &mut Vec<u8>, step: usize) {
    out.resize(out.len().next_multiple_of(step), 0);
}

/// The sections behind the first, and the checksum at the end.
fn sections(mut out: Vec<u8>, more: Vec<(&[u8; 4], Vec<u8>)>) -> Vec<u8> {
    let length = out.len() as u32;
    out[4..8].copy_from_slice(&length.to_be_bytes());
    for (name, inside) in more.into_iter().chain([(b"CHKS", vec![0; 12])]) {
        out.extend(name);
        out.extend((inside.len() as u32 + 8).to_be_bytes());
        out.extend(inside);
    }
    let mut file = nyxara_formats::metadata::pso::grow::File { bytes: out, first: 0 };
    file.seal();
    file.bytes
}

impl Making {
    pub fn class(mut self, name: u32, size: u32, members: &[Member]) -> Making {
        self.classes.push((name, size, members.to_vec()));
        self
    }

    pub fn choices(mut self, name: u32, list: &[(i64, u32)]) -> Making {
        self.choices.push((name, list.to_vec()));
        self
    }

    pub fn block(mut self, class: u32, values: &[Put]) -> Making {
        self.blocks.push((class, values.to_vec()));
        self
    }

    fn members(&self) -> Vec<u8> {
        let members = self.classes.iter().flat_map(|class| &class.2);
        members.flat_map(|&(name, at, kind, item, detail)| low(&[Word(name), Word(at), Byte(kind), Byte(0), Short(item), Word(detail)])).collect()
    }

    fn numbers(&self) -> Vec<u8> {
        self.choices.iter().flat_map(|choices| &choices.1).flat_map(|&(number, word)| [number.to_le_bytes(), (word as u64).to_le_bytes()].concat()).collect()
    }

    /// As a file, the root being the start of block `root`.
    pub fn file(&self, root: u32) -> Vec<u8> {
        let mut out = b"PSIN\0\0\0\0".to_vec();
        for (class, values) in &self.blocks {
            out.extend(low(&[Word(*class), Word(length(values) as u32), Raw(vec![0xAA; 8])]));
        }
        for (_, values) in &self.blocks {
            fill(&mut out, 16);
            out.extend(low(values));
        }
        fill(&mut out, 16);
        let mut schema: Vec<u8> = self.classes.iter().flat_map(|(name, size, members)| low(&[Word(*name), Raw(vec![0; 12]), Raw(vec![0xAA; 8]), Word(*size), Short(0), Short(members.len() as u16)])).collect();
        schema.extend(self.members());
        let mut choices: Vec<u8> = self.choices.iter().flat_map(|(name, list)| low(&[Word(*name), Word(0), Raw(vec![0xEE; 8]), Word(list.len() as u32), Word(0)])).collect();
        choices.extend(self.numbers());
        let head = low(&[Raw(b"0DRP\x7A".to_vec()), Raw(vec![0; 11]), Link(root, 0), Raw(vec![0; 0x38])]);
        sections(out, vec![(b"LSCH", schema), (b"LENM", choices), (b"LRSC", head)])
    }

    /// As a file of the older form.
    pub fn older(&self, root: u32) -> Vec<u8> {
        let mut out = b"PSIN\0\0\0\0".to_vec();
        let mut map = high(&[Word(root), Word(0), Short(self.blocks.len() as u16), Raw(vec![0x70; 6])]);
        for (class, values) in &self.blocks {
            fill(&mut out, 16);
            map.extend(high(&[Word(*class), Word(out.len() as u32), Word(0), Word(length(values) as u32)]));
            out.extend(high(values));
        }
        let member = |&(name, at, kind, item, detail): &Member| {
            let (old, sub) = (0..=255).flat_map(|old| (0..16).map(move |sub| (old, sub))).find(|&(old, sub)| newer(old, sub) == kind).unwrap();
            let refers = match kind {
                80..=95 => [Short(detail as u16), Short(item)],
                112..=127 => [Short(detail as u16), Short((detail >> 16) as u16)],
                _ => [Word(detail), Raw(Vec::new())],
            };
            high(&[&[Word(name), Byte(old), Byte(sub), Short(at as u16)], &refers[..]].concat())
        };
        let classes = self.classes.iter().map(|(name, size, members)| {
            let head = high(&[Short(0), Short(members.len() as u16), Word(*size), Word(0)]);
            (*name, [head, members.iter().flat_map(member).collect()].concat())
        });
        let choices = self.choices.iter().map(|(name, list)| {
            let rows: Vec<u8> = list.iter().flat_map(|(number, word)| [word.to_be_bytes().to_vec(), vec![0; 4], number.to_be_bytes().to_vec()].concat()).collect();
            (*name, [high(&[Byte(1), Byte(0), Short(list.len() as u16)]), rows].concat())
        });
        let elements: Vec<(u32, Vec<u8>)> = classes.chain(choices).collect();
        let mut schema = high(&[Word(elements.len() as u32)]);
        let mut at = 12 + 8 * elements.len();
        for (name, bytes) in &elements {
            schema.extend(high(&[Word(*name), Word(at as u32)]));
            at += bytes.len();
        }
        schema.extend(elements.into_iter().flat_map(|element| element.1));
        sections(out, vec![(b"PMAP", map), (b"PSCH", schema)])
    }

    /// As a resource and the length of its first block. The last block of values is in its second.
    pub fn resource(&self, root: u32) -> (Vec<u8>, u64) {
        let address = |at: usize| Raw((0x5000_0000 + at as u64).to_le_bytes().to_vec());
        let classes = 0x60;
        let members = classes + 32 * self.classes.len();
        let choices = members + self.members().len();
        let numbers = choices + 24 * self.choices.len();
        let rows = numbers + self.numbers().len();
        let counts = [self.classes.len(), self.choices.len(), self.blocks.len()].map(|count| Short(count as u16));
        let mut out = low(&[Raw(vec![0; 16]), Raw(b"0DRP\x7A".to_vec()), Raw(vec![0; 11]), Link(root, 0), address(classes), address(choices), address(rows), Raw(vec![0; 8])]);
        out.extend(low(&counts));
        out.resize(classes, 0);
        let mut at = members;
        for (name, size, members) in &self.classes {
            out.extend(low(&[Word(*name), Raw(vec![0; 12]), address(at), Word(*size), Short(0), Short(members.len() as u16)]));
            at += 16 * members.len();
        }
        out.extend(self.members());
        at = numbers;
        for (name, list) in &self.choices {
            out.extend(low(&[Word(*name), Word(0), address(at), Word(list.len() as u32), Word(0)]));
            at += 16 * list.len();
        }
        out.extend(self.numbers());
        out.resize(rows + 16 * self.blocks.len(), 0);
        let mut first = 0;
        for (number, (class, values)) in self.blocks.iter().enumerate() {
            fill(&mut out, 16);
            let place = if number + 1 < self.blocks.len() { address(out.len()) } else { Raw(0x6000_0000u64.to_le_bytes().to_vec()) };
            first = out.len();
            out[rows + 16 * number..][..16].copy_from_slice(&low(&[Word(*class), Word(length(values) as u32), place]));
            out.extend(low(values));
        }
        (out, first as u64)
    }
}
