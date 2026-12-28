//! Game data as JSON, for looking things up and for other programs. It cannot be turned back; XML (`xml.rs`) is for changing.
//!
//! A record is an object with its class in `$type`, a list an array, a link that leads nowhere is null. Numbers are numbers, names
//! and choices are words where these are known and `0x` with their hash where they are not. `{"$hex": …}` has bytes whose meaning
//! is not known.

use super::record::Record;
use super::tree::{Part, Walk, What};
use super::value::Shape;
use super::{Layout, Words};
use crate::resource::{half, values};
use anyhow::Result;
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

    fn shown(&self, part: &Part, words: Words) -> Value {
        match &part.what {
            What::Nothing => Value::Null,
            What::Value(slot) => self.plain(slot.shape, &self.slot(slot), slot.choices, words),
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
        let mut walk = Walk { layout: self.layout, left: 8 * self.layout.bytes.len() + 1024 };
        Ok(self.layout.object(self.class, &walk.record(self.class, at, 0)?, words))
    }
}

/// All that is in a file, or in a resource whose first block is `first` bytes long: `root` with everything the root leads to,
/// `choices` with the words of each choice and their numbers, and `blocks` with the class and the length of each block. None if
/// there is no root.
pub fn to_json(bytes: &[u8], first: usize, words: Words) -> Result<Option<Value>> {
    let Some(layout) = Layout::read(bytes, first)? else { return Ok(None) };
    let Some((root, _)) = layout.tree()? else { return Ok(None) };
    let choices: Map<String, Value> = layout.choices.iter().map(|choices| {
        let list: Map<String, Value> = choices.list.iter().map(|(number, word)| (named(*word, words), (*number).into())).collect();
        (named(choices.name, words), list.into())
    }).collect();
    let blocks: Vec<Value> = layout.blocks.iter().map(|block| json!([named(block.class, words), block.length])).collect();
    Ok(Some(json!({ "root": layout.shown(&root, words), "choices": choices, "blocks": blocks })))
}
