//! Game data as XML: an element for each member, `<Item>` for those of a list. An element has
//! - `type` with the class of its record;
//! - `n` with the number of its items;
//! - `null="1"` for a link that leads nowhere;
//! - `hex="1"` for bytes whose meaning is not known.
//!
//! The root has the number of its block in `block`, too. A name that is not known is its hash after `_0x`.

use nyxara_core::error::Result;
use nyxara_formats::metadata::pso::tree::{Part, What};
use nyxara_formats::metadata::pso::value::Shape;
use nyxara_formats::metadata::pso::{document, is_resource, Layout, Words};
use std::fmt::Write;

const NOTE: &str = "Values can be changed. An <Item> can be added to a list (count it in n) or taken out of it (delete=\"1\"). Links stay as they are.";

/// The name of an element or a type.
pub(super) fn tag(hash: u32, words: Words) -> String {
    let is_start = |letter: char| letter.is_ascii_alphabetic() || letter == '_';
    let fits = |word: &String| word.starts_with(is_start) && word.chars().all(|letter| is_start(letter) || letter.is_ascii_digit() || ".-".contains(letter));
    words(hash).filter(fits).unwrap_or_else(|| format!("_0x{hash:08X}"))
}

pub(super) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(letter),
        }
    }
    out
}

struct Writer<'a> {
    layout: &'a Layout<'a>,
    words: Words<'a>,
    out: String,
}

impl Writer<'_> {
    /// A line with an element whose tag is followed by `more`, `depth` elements deep.
    fn line(&mut self, depth: usize, text: std::fmt::Arguments) {
        let _ = writeln!(self.out, "{:1$}{text}", "", 2 * depth);
    }

    fn part(&mut self, part: &Part, depth: usize) {
        let tag = part.name.map_or("Item".into(), |name| tag(name, self.words));
        match &part.what {
            What::Nothing => self.line(depth, format_args!("<{tag} null=\"1\" />")),
            What::Value(slot) => {
                let text = slot.shape.show(&self.layout.slot(slot), self.layout.list_of(slot.choices), self.words);
                let mark = if matches!(slot.shape, Shape::Raw { .. }) { " hex=\"1\"" } else { "" };
                self.line(depth, format_args!("<{tag}{mark}>{}</{tag}>", escaped(&text)));
            }
            What::List { items, .. } if items.is_empty() => self.line(depth, format_args!("<{tag} n=\"0\" />")),
            What::List { items, .. } => {
                self.line(depth, format_args!("<{tag} n=\"{}\">", items.len()));
                self.parts(items, &tag, depth);
            }
            What::Record { class, parts, .. } => {
                let class = self::tag(*class, self.words);
                self.line(depth, format_args!("<{tag} type=\"{class}\">"));
                self.parts(parts, &tag, depth);
            }
        }
    }

    fn parts(&mut self, parts: &[Part], tag: &str, depth: usize) {
        parts.iter().for_each(|part| self.part(part, depth + 1));
        self.line(depth, format_args!("</{tag}>"));
    }
}

/// The values of a file, or of a resource whose first block is `first` bytes long; None if it has no root that leads to
/// them.
pub fn to_xml(bytes: &[u8], first: u64, words: Words) -> Result<Option<String>> {
    let Some(layout) = Layout::read(bytes, first as usize)? else { return Ok(None) };
    let Some((root, block)) = layout.tree()? else { return Ok(None) };
    let What::Record { class, parts, .. } = &root.what else { return Ok(None) };
    let sort = if is_resource(bytes) { "PSO resource" } else { "PSIN" };
    let mut writer = Writer { layout: &layout, words, out: format!("<?xml version=\"1.0\"?>\n<!-- {sort} data (Nyxara). {NOTE} -->\n") };
    let tag = tag(*class, words);
    writer.line(0, format_args!("<{tag} type=\"{tag}\" block=\"{block}\">"));
    writer.parts(parts, &tag, 0);
    Ok(Some(writer.out))
}

/// Everything that can be told about a `PSIN` file: its values, else the document in it, else its schema.
pub fn in_words(bytes: &[u8], words: Words) -> Result<String> {
    if let Some(xml) = to_xml(bytes, 0, words)? {
        return Ok(xml);
    }
    let layout = Layout::read(bytes, 0)?;
    if let Some(document) = layout.as_ref().and_then(|layout| document::xml(layout, words)) {
        return Ok(document);
    }
    let name = |hash: u32| escaped(&words(hash).unwrap_or_else(|| format!("0x{hash:08X}")));
    let mut out = String::from("<?xml version=\"1.0\"?>\n<!-- Only the schema of this file could be read, not its values. -->\n<psin>\n");
    for class in layout.iter().flat_map(|layout| &layout.classes) {
        let _ = writeln!(out, "  <struct name=\"{}\" size=\"{}\">", name(class.name), class.size);
        for member in &class.members {
            let _ = writeln!(out, "    <member name=\"{}\" offset=\"{}\" type=\"{}\" />", name(member.name), member.at, member.kind);
        }
        out.push_str("  </struct>\n");
    }
    for choices in layout.iter().flat_map(|layout| &layout.choices) {
        let _ = writeln!(out, "  <enum name=\"{}\">", name(choices.name));
        for (number, word) in &choices.list {
            let _ = writeln!(out, "    <value name=\"{}\" value=\"{number}\" />", name(*word));
        }
        out.push_str("  </enum>\n");
    }
    out.push_str("</psin>\n");
    Ok(out)
}
