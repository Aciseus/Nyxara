//! Documents: XML that the game's tools kept as such, as lists of elements and attributes. Its record starts with five
//! lists: attributes at 0, texts at 0x10 (not read), vectors at 0x20, 64-bit numbers at 0x30 and elements at 0x40.

use nyxara_core::resource::value;
use nyxara_formats::metadata::pso::xml::{escaped, tag};
use nyxara_formats::metadata::pso::{Layout, Words};
use std::fmt::Write;

/// The class of the record.
pub const CLASS: u32 = 0xDE39_6FE2;

/// The number of an element that stands for none.
const NONE: u16 = 0xFFFF;

struct Document<'a> {
    attributes: &'a [u8],
    vectors: &'a [u8],
    numbers: &'a [u8],
    elements: &'a [u8],
    words: Words<'a>,
    /// Elements that may still be written: links that go round in a circle end here.
    left: usize,
    out: String,
}

/// The document in a file as XML; None if there is none.
pub fn xml(layout: &Layout, words: Words) -> Option<String> {
    let block = layout.blocks.iter().find(|block| block.class == CLASS && layout.class(CLASS).is_some())?;
    let record = layout.bytes[block.at..].get(..block.length.min(0x50)).filter(|record| record.len() == 0x50)?;
    let [attributes, vectors, numbers, elements] = [(0, 16), (0x20, 12), (0x30, 8), (0x40, 16)].map(|(at, width)| layout.list(record, at, width));
    let mut document = Document { attributes, vectors, numbers, elements, words, left: elements.len() / 16, out: String::from("<?xml version=\"1.0\"?>\n") };
    document.element(0, 0);
    Some(document.out)
}

impl Document<'_> {
    /// Element `number`: name, parent, first child, next, previous, first attribute, how many attributes.
    /// Returns the next one.
    fn element(&mut self, number: u16, depth: usize) -> Option<u16> {
        let element = self.elements.get(16 * number as usize..)?;
        self.left = self.left.checked_sub(1)?;
        let name = tag(value(element, 0)?, self.words);
        let [_, child, next, _, first] = value::<[u16; 5]>(element, 4)?;
        let _ = write!(self.out, "{:1$}<{name}", "", 2 * depth);
        for number in (first as usize..).take(element[14] as usize) {
            self.attribute(number);
        }
        if child == NONE {
            self.out.push_str(" />\n");
        } else {
            self.out.push_str(">\n");
            let mut inside = Some(child).filter(|_| depth < 64);
            while let Some(number) = inside {
                inside = self.element(number, depth + 1);
            }
            let _ = writeln!(self.out, "{:1$}</{name}>", "", 2 * depth);
        }
        Some(next).filter(|next| *next != NONE)
    }

    /// Attribute `number`: name, hash of its text, its value, what the value is.
    fn attribute(&mut self, number: usize) -> Option<()> {
        let attribute = self.attributes.get(16 * number..)?;
        let [name, _, bits] = value::<[u32; 3]>(attribute, 0)?;
        let place = bits as usize;
        let text = match attribute[12] {
            0 => (self.words)(bits).unwrap_or_else(|| format!("0x{bits:08X}")),
            1 => match value::<[f32; 3]>(self.vectors, 12 * place) {
                Some([x, y, z]) => format!("{x:.6}, {y:.6}, {z:.6}"),
                None => format!("vec3[{place}]"),
            },
            2 => format!("{:.6}", f32::from_bits(bits)),
            3 => (bits as i32).to_string(),
            4 => (bits != 0).to_string(),
            5 => value::<u64>(self.numbers, 8 * place).map_or_else(|| format!("u64[{place}]"), |number| format!("0x{number:016x}")),
            _ => format!("0x{bits:08x}"),
        };
        let _ = write!(self.out, " {}=\"{}\"", tag(name, self.words), escaped(&text));
        Some(())
    }
}
