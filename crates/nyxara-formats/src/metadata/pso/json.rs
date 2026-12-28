//! Game data as JSON, for looking things up and for other programs. It cannot be turned back; XML (`xml.rs`) is for changing.
//!
//! A record is an object with its class in `$type`, a list an array, a link that leads nowhere is null. Numbers are numbers, names
//! and choices are words where these are known and `0x` with their hash where they are not. Flags are a list of those that are set: a
//! word, or the number of the bit. `{"$hex": …}` has bytes whose meaning is not known.

use nyxara_core::error::Result;
use nyxara_core::resource::{half, values};
use nyxara_formats::metadata::pso::record::Record;
use nyxara_formats::metadata::pso::tree::{Part, Slot, Walk, What};
use nyxara_formats::metadata::pso::value::Shape;
use nyxara_formats::metadata::pso::{kind, Form, Layout, Words};
use serde_json::{json, Map, Value};

/// A hash as the name it is of, or in digits.
pub fn named(hash: u32, words: Words) -> String {
    words(hash).unwrap_or_else(|| format!("0x{hash:08X}"))
}

/// A number with as many digits as it needs; JSON has none for what is not a number.
fn number(number: f32) -> Value {
    number.to_string().parse::<f64>().ok().filter(|number| number.is_finite()).map_or_else(|| number.to_string().into(), Value::from)
}

impl Layout<'_> {
    fn plain(&self, shape: Shape, bytes: &[u8], choices: u32, words: Words) -> Value {
        let text = || shape.show(bytes, self.list_of(choices), words);
        match shape {
            Shape::Flag => (bytes[0] != 0).into(),
            Shape::Whole { .. } => text().parse::<i64>().map(Value::from).or_else(|_| text().parse::<u64>().map(Value::from)).unwrap_or_else(|_| text().into()),
            Shape::Half => number(half(u16::from_le_bytes([bytes[0], bytes[1]]))),
            Shape::Floats { count: 1, .. } => values::<f32>(bytes).next().map_or(Value::Null, number),
            Shape::Floats { count, .. } => values::<f32>(bytes).take(count).map(number).collect(),
            Shape::Name => match values::<u32>(bytes).next() {
                Some(0) | None => Value::Null,
                Some(hash) => named(hash, words).into(),
            },
            Shape::Choice { .. } => text().parse::<i64>().map_or_else(|_| text().into(), Value::from),
            Shape::Raw { .. } => json!({ "$hex": text() }),
        }
    }

    /// A value that XML has as bytes only. None if there is more to it than is known.
    fn special(&self, slot: &Slot, bytes: &[u8], words: Words) -> Option<Value> {
        let ordered = |bytes: &[u8]| -> u64 {
            let add = |number: u64, byte: &u8| number << 8 | *byte as u64;
            if self.form == Form::Older { bytes.iter().fold(0, add) } else { bytes.iter().rev().fold(0, add) }
        };
        let text = |link: u64, most: usize| -> Option<Value> {
            if link & (1 << 56) - 1 == 0 { return Some(Value::Null); }
            let there = self.resolve(link)?.1;
            let there = &there[..there.len().min(most)];
            let end = there.iter().position(|byte| *byte == 0).unwrap_or(there.len());
            Some(String::from_utf8_lossy(&there[..end]).into())
        };
        match slot.kind {
            kind::OWN_NAME => Some(match ordered(bytes) { 0 => Value::Null, hash => named(hash as u32, words).into() }),
            kind::TEXT => text(self.link(slot.at).ok()?, usize::MAX),
            kind::SHORT_TEXT if bytes[15] & 0x80 != 0 => {
                let own = &bytes[..(bytes[15] as usize & 0x7F).min(15)];
                Some(String::from_utf8_lossy(own).trim_end_matches('\0').into())
            }
            kind::SHORT_TEXT => text(self.link(slot.at).ok()?, ordered(&bytes[8..10]) as usize),
            _ if kind::LONG_NAME.contains(&slot.kind) => Some(match ordered(bytes) { 0 => Value::Null, hash => format!("0x{hash:016X}").into() }),
            _ => {
                let width = 1 << kind::FLAGS.iter().position(|flags| *flags == slot.kind)?;
                let choices = self.list_of(slot.choices);
                let set = bytes.chunks_exact(width).enumerate().flat_map(|(place, bits)| {
                    let bits = ordered(bits);
                    (0..8 * width).filter(move |bit| bits >> bit & 1 == 1).map(move |bit| 8 * width * place + bit)
                });
                Some(set.map(|bit| choices.iter().find(|choice| choice.0 == bit as i64).and_then(|choice| words(choice.1)).map_or_else(|| Value::from(bit), Value::from)).collect())
            }
        }
    }

    fn shown(&self, part: &Part, words: Words) -> Value {
        match &part.what {
            What::Nothing => Value::Null,
            What::Value(slot) => {
                let bytes = self.slot(slot);
                let special = if matches!(slot.shape, Shape::Raw { .. }) && slot.kind != 0 { self.special(slot, &bytes, words) } else { None };
                special.unwrap_or_else(|| self.plain(slot.shape, &bytes, slot.choices, words))
            }
            What::List { items, .. } => items.iter().map(|item| self.shown(item, words)).collect(),
            What::Record { class, parts, .. } => self.object(*class, parts, words),
        }
    }

    fn object(&self, class: u32, parts: &[Part], words: Words) -> Value {
        let mut object = Map::from_iter([("$type".to_string(), named(class, words).into())]);
        object.extend(parts.iter().map(|part| (named(part.name.unwrap_or(0), words), self.shown(part, words))));
        object.into()
    }
}

impl Record<'_, '_> {
    /// Everything in the record and in what it leads to.
    pub fn json(&self, words: Words) -> Result<Value> {
        let at = self.bytes.as_ptr() as usize - self.layout.bytes.as_ptr() as usize;
        let mut walk = Walk::of_every_list(self.layout);
        Ok(self.layout.object(self.class, &walk.record(self.class, at, 0)?, words))
    }
}

/// All that is in a file, or in a resource whose first block is `first` bytes long: `root` with everything the root leads to,
/// `choices` with the words of each choice and their numbers, and `blocks` with the class and the length of each block. None if
/// there is no root.
pub fn to_json(bytes: &[u8], first: usize, words: Words) -> Result<Option<Value>> {
    let Some(layout) = Layout::read(bytes, first)? else { return Ok(None) };
    let Some((root, _)) = layout.tree_of(Walk::of_every_list(&layout))? else { return Ok(None) };
    let choices: Map<String, Value> = layout.choices.iter().map(|choices| {
        let list: Map<String, Value> = choices.list.iter().map(|(number, word)| (named(*word, words), (*number).into())).collect();
        (named(choices.name, words), list.into())
    }).collect();
    let blocks: Vec<Value> = layout.blocks.iter().map(|block| json!([named(block.class, words), block.length])).collect();
    Ok(Some(json!({ "root": layout.shown(&root, words), "choices": choices, "blocks": blocks })))
}
