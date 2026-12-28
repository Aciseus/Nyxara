//! RBF0 files, the binary XML of the game's menus and tables: to XML, and from it again.
//!
//! Such a file is a row of tokens of 16 bits. The lowest 12 bits are the number of a name, the highest 4 the sort of
//! token; larger numbers have a token of 32 bits behind 0xFFFE. A name comes with its first use. An element starts with
//! sort 0 and has 4 zeros, the number of its attributes, these, and what is inside up to 0xFFFF. The other sorts are
//! values: as attributes, or as elements that have nothing but one value or a place (`x`, `y`, `z`). 0xFFFD is a text.
//! The numbers have 8 bytes if the file starts with 0xFFFB and version 1, and 4 if it does not.
//!
//! In the XML all is inside `<rbf>`. A value starts with what it is, `int:5`, `float:0.5` or `bool:true`, and is text
//! without that, or with `str:`. What XML cannot show as text is in `<rbf-bytes>` as hexadecimal numbers, but the points of a
//! `content="vec2v_array"` are in `<rbf-points>`, two numbers in a line.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::{value, Cursor};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

pub const MAGIC: &[u8] = b"RBF0";

const VERSION: u16 = 0xFFFB;
const COMMENT: u16 = 0xFFFC;
const TEXT: u16 = 0xFFFD;
const LONG: u16 = 0xFFFE;
const END: u16 = 0xFFFF;

/// The sorts of tokens.
const ELEMENT: u8 = 0;
const INT: u8 = 1;
const TRUE: u8 = 2;
const FALSE: u8 = 3;
const FLOAT: u8 = 4;
const PLACE: u8 = 5;
const STRING: u8 = 6;

/// How deep elements can be in each other. The game's files have 37 at most.
const DEEPEST: usize = 256;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    String(Vec<u8>),
    Int(i64),
    /// With 8 bytes and with 4.
    Double(f64),
    Float(f32),
    Bool(bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Element {
    name: String,
    attributes: Vec<(String, Value)>,
    inside: Vec<Inside>,
}

#[derive(Clone, Debug, PartialEq)]
enum Inside {
    Element(Element),
    Text(Vec<u8>),
}

impl Element {
    /// The sort of token that has room for the whole element.
    fn short(&self) -> Option<u8> {
        if !self.inside.is_empty() {
            return None;
        }
        let is = |number: usize, name: &str| self.attributes[number].0 == name;
        match &self.attributes[..] {
            [(name, value)] if name == "value" && !matches!(value, Value::String(_)) => Some(value.sort()),
            [(_, Value::Float(_)), (_, Value::Float(_)), (_, Value::Float(_))] if is(0, "x") && is(1, "y") && is(2, "z") => Some(PLACE),
            _ => None,
        }
    }
}

impl Value {
    fn sort(&self) -> u8 {
        match self {
            Value::Int(_) => INT,
            Value::Bool(true) => TRUE,
            Value::Bool(false) => FALSE,
            Value::Double(_) | Value::Float(_) => FLOAT,
            Value::String(_) => STRING,
        }
    }

    fn write(&self, wide: bool, out: &mut Vec<u8>) -> Result<()> {
        match self {
            Value::Bool(_) => {}
            Value::Int(number) if wide => out.extend(number.to_le_bytes()),
            Value::Int(number) => out.extend(i32::try_from(*number).with_context(|| format!("{number} is too large: this file has numbers of 4 bytes"))?.to_le_bytes()),
            Value::Double(number) if wide => out.extend(number.to_le_bytes()),
            Value::Double(number) => out.extend((*number as f32).to_le_bytes()),
            Value::Float(number) if wide => out.extend(f64::from(*number).to_le_bytes()),
            Value::Float(number) => out.extend(number.to_le_bytes()),
            Value::String(text) => {
                out.extend(u16::try_from(text.len()).context("a text of more than 65535 bytes")?.to_le_bytes());
                out.extend(text);
            }
        }
        Ok(())
    }

    /// As the XML has it.
    fn show(&self) -> Result<String> {
        Ok(match self {
            Value::Int(number) => format!("int:{number}"),
            Value::Bool(yes) => format!("bool:{yes}"),
            // what is no number has more than one form, so its bits are shown
            Value::Double(number) if !number.is_finite() => format!("float:0x{:016X}", number.to_bits()),
            Value::Float(number) if !number.is_finite() => format!("float:0x{:08X}", number.to_bits()),
            Value::Double(number) => format!("float:{number:?}"),
            Value::Float(number) => format!("float:{number:?}"),
            Value::String(bytes) => {
                let text = std::str::from_utf8(bytes).ok().filter(|text| text.chars().all(in_xml)).context("a text that XML cannot show")?;
                let prefix = if ["int:", "float:", "bool:", "str:"].iter().any(|prefix| text.starts_with(prefix)) { "str:" } else { "" };
                format!("{prefix}{text}")
            }
        })
    }

    fn parse(text: &str, wide: bool) -> Result<Value> {
        let (kind, rest) = text.split_once(':').unwrap_or(("", text));
        let value = match kind {
            "int" => rest.parse().ok().map(Value::Int),
            "bool" => rest.parse().ok().map(Value::Bool),
            "float" => match rest.strip_prefix("0x") {
                Some(bits) if bits.len() > 8 => u64::from_str_radix(bits, 16).ok().map(|bits| Value::Double(f64::from_bits(bits))),
                Some(bits) => u32::from_str_radix(bits, 16).ok().map(|bits| Value::Float(f32::from_bits(bits))),
                None if wide => rest.parse().ok().map(Value::Double),
                None => rest.parse().ok().map(Value::Float),
            },
            "str" => Some(Value::String(rest.into())),
            _ => Some(Value::String(text.into())),
        };
        value.with_context(|| format!("\"{rest}\" is no {kind}"))
    }
}

struct File {
    version: Option<u16>,
    root: Element,
}

fn is_wide(version: Option<u16>) -> bool {
    version == Some(1)
}

/// Goes through a file.
struct Reader<'a> {
    file: Cursor<'a>,
    names: Vec<String>,
    wide: bool,
}

impl Reader<'_> {
    /// The sort of a token and its name.
    fn named(&mut self, token: u16) -> Result<(u8, String)> {
        let (sort, number) = match token {
            LONG => {
                let long = self.file.get::<u32>()?;
                (long >> 28, long & 0xFFF_FFFF)
            }
            _ => (u32::from(token >> 12), u32::from(token & 0xFFF)),
        };
        if number as usize == self.names.len() {
            let length = self.file.get::<u16>()?;
            let name = String::from_utf8(self.file.take(length.into())?.to_vec()).context("a name that is no text")?;
            self.names.push(name);
        }
        let name = self.names.get(number as usize).with_context(|| format!("the name {number} was not given before"))?;
        Ok((sort as u8, name.clone()))
    }

    /// A value of this sort, if it is one.
    fn value(&mut self, sort: u8) -> Result<Option<Value>> {
        Ok(Some(match (sort, self.wide) {
            (INT, true) => Value::Int(self.file.get()?),
            (INT, false) => Value::Int(self.file.get::<i32>()?.into()),
            (FLOAT, true) => Value::Double(self.file.get()?),
            (FLOAT, false) => Value::Float(self.file.get()?),
            (TRUE | FALSE, _) => Value::Bool(sort == TRUE),
            _ => return Ok(None),
        }))
    }

    /// What follows the name of an element.
    fn element(&mut self, name: String, depth: usize) -> Result<Element> {
        ensure!(depth <= DEEPEST, "more than {DEEPEST} elements are in each other");
        let zeros: [u16; 2] = self.file.get()?;
        ensure!(zeros == [0, 0], "<{name}> starts with {zeros:?}, and it is not known what that means");
        let mut element = Element { name, ..Element::default() };
        for _ in 0..self.file.get::<u16>()? {
            let token = self.file.get()?;
            let (sort, name) = self.named(token)?;
            let value = if sort == STRING {
                let length = self.file.get::<u16>()?;
                Value::String(self.file.take(length.into())?.to_vec())
            } else {
                self.value(sort)?.with_context(|| format!("the attribute {name} has the sort {sort}, which is not known"))?
            };
            element.attributes.push((name, value));
        }
        loop {
            match self.file.get()? {
                END => return Ok(element),
                TEXT => {
                    let length = self.file.get::<u32>()?;
                    element.inside.push(Inside::Text(self.file.take(length as usize)?.to_vec()));
                }
                token @ (VERSION | COMMENT) => bail!("the token {token:X} in <{}>, which is not known there", element.name),
                token => {
                    let (sort, name) = self.named(token)?;
                    let inner = match sort {
                        ELEMENT => self.element(name, depth + 1)?,
                        PLACE => {
                            let place = self.file.get::<[f32; 3]>()?;
                            Element { name, attributes: ["x", "y", "z"].iter().zip(place).map(|(name, number)| (name.to_string(), Value::Float(number))).collect(), inside: Vec::new() }
                        }
                        _ => {
                            let value = self.value(sort)?.with_context(|| format!("<{name}> has the sort {sort}, which is not known"))?;
                            Element { name, attributes: vec![("value".into(), value)], inside: Vec::new() }
                        }
                    };
                    element.inside.push(Inside::Element(inner));
                }
            }
        }
    }
}

impl File {
    fn read(file: &[u8]) -> Result<File> {
        ensure!(file.starts_with(MAGIC), "this is no RBF0 file");
        let mut reader = Reader { file: Cursor { bytes: file, at: MAGIC.len() }, names: Vec::new(), wide: false };
        let mut read = || {
            let mut token: u16 = reader.file.get()?;
            let mut version = None;
            if token == VERSION {
                version = Some(reader.file.get()?);
                token = reader.file.get()?;
            }
            reader.wide = is_wide(version);
            let (sort, name) = reader.named(token)?;
            ensure!(sort == ELEMENT, "it does not start with an element");
            let root = reader.element(name, 1)?;
            Ok(File { version, root })
        };
        let read = read().with_context(|| format!("at byte {}", reader.file.at))?;
        ensure!(reader.file.at == file.len(), "there are {} bytes behind the last element", file.len() - reader.file.at);
        Ok(read)
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut writer = Writer { out: MAGIC.to_vec(), names: HashMap::new(), wide: is_wide(self.version) };
        if let Some(version) = self.version {
            writer.out.extend([VERSION, version].iter().flat_map(|word| word.to_le_bytes()));
        }
        writer.whole(&self.root)?;
        Ok(writer.out)
    }
}

struct Writer<'a> {
    out: Vec<u8>,
    /// Their numbers.
    names: HashMap<&'a str, u32>,
    wide: bool,
}

impl<'a> Writer<'a> {
    fn token(&mut self, sort: u8, name: &'a str) -> Result<()> {
        let next = self.names.len() as u32;
        let number = *self.names.entry(name).or_insert(next);
        if number < 1 << 12 {
            self.out.extend((u16::from(sort) << 12 | number as u16).to_le_bytes());
        } else {
            self.out.extend(LONG.to_le_bytes());
            self.out.extend((u32::from(sort) << 28 | number).to_le_bytes());
        }
        if number == next {
            Value::String(name.into()).write(self.wide, &mut self.out).with_context(|| format!("the name {name}"))?;
        }
        Ok(())
    }

    fn whole(&mut self, element: &'a Element) -> Result<()> {
        self.token(ELEMENT, &element.name)?;
        self.out.extend([0; 4]);
        self.out.extend(u16::try_from(element.attributes.len()).with_context(|| format!("<{}> has too many attributes", element.name))?.to_le_bytes());
        for (name, value) in &element.attributes {
            self.token(value.sort(), name)?;
            value.write(self.wide, &mut self.out).with_context(|| format!("<{}>, attribute {name}", element.name))?;
        }
        for inside in &element.inside {
            match inside {
                Inside::Element(inner) => self.element(inner)?,
                Inside::Text(text) => {
                    self.out.extend(TEXT.to_le_bytes());
                    self.out.extend(u32::try_from(text.len()).context("a text of more than 4 GB")?.to_le_bytes());
                    self.out.extend(text);
                }
            }
        }
        self.out.extend(END.to_le_bytes());
        Ok(())
    }

    /// An element inside another one: a value alone has a shorter form there.
    fn element(&mut self, element: &'a Element) -> Result<()> {
        let Some(sort) = element.short() else { return self.whole(element) };
        self.token(sort, &element.name)?;
        for (_, value) in &element.attributes {
            // a place has 4 bytes for each number, whatever the version
            value.write(self.wide && sort != PLACE, &mut self.out).with_context(|| format!("<{}>", element.name))?;
        }
        Ok(())
    }
}

/// Whether XML can have the character.
fn in_xml(letter: char) -> bool {
    match letter {
        '\t' | '\n' | '\r' => true,
        _ => letter >= ' ' && !matches!(letter, '\u{FFFE}' | '\u{FFFF}'),
    }
}

/// The character that a name starts with when it is written as `_x003A_`, and the length of that.
fn written_out(name: &str) -> Option<(char, usize)> {
    let digits = name.strip_prefix("_x")?.split_once('_')?.0;
    let fits = (4..=6).contains(&digits.len()) && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let letter = u32::from_str_radix(digits, 16).ok().filter(|_| fits).and_then(char::from_u32)?;
    Some((letter, digits.len() + 3))
}

/// A name with only such characters as the names of XML can have. The others are written out as numbers.
fn tag(name: &str) -> String {
    let mut tag = String::with_capacity(name.len());
    for (at, letter) in name.char_indices() {
        let stays = match letter {
            '0'..='9' => at > 0,
            '_' => written_out(&name[at..]).is_none(),
            _ => letter.is_ascii_alphabetic(),
        };
        if stays {
            tag.push(letter);
        } else {
            let _ = write!(tag, "_x{:04X}_", letter as u32);
        }
    }
    tag
}

fn name_of(tag: &str) -> String {
    let (mut name, mut rest) = (String::with_capacity(tag.len()), tag);
    while let Some(first) = rest.chars().next() {
        let (letter, length) = written_out(rest).unwrap_or((first, first.len_utf8()));
        name.push(letter);
        rest = &rest[length..];
    }
    name
}

fn escaped(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            // reading would make these a line break or a space
            '\r' => out.push_str("&#13;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\t' if attribute => out.push_str("&#9;"),
            _ => out.push(letter),
        }
    }
    out
}

/// A text as XML can show it: the one zero at its end is not shown.
fn shown(text: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(text.strip_suffix(b"\0")?).ok()?;
    text.chars().all(in_xml).then_some(text)
}

/// The points in a text of an element whose `content` says that it has some: 16 bytes for each, of which the last 8 are 0.
fn points(element: &Element, text: &[u8]) -> Option<String> {
    let says = element.attributes.iter().any(|(name, value)| name == "content" && *value == Value::String(b"vec2v_array".to_vec()));
    if !says || text.is_empty() || text.len() % POINT != 0 {
        return None;
    }
    let point = |point: &[u8]| {
        let [x, y] = value::<[f32; 2]>(point, 0).filter(|numbers| numbers.iter().all(|number| number.is_finite()) && point[8..] == [0; 8])?;
        Some(format!("{x:?}, {y:?}"))
    };
    text.chunks_exact(POINT).map(point).collect::<Option<Vec<_>>>().map(|lines| lines.join("\n"))
}

const POINT: usize = 16;

fn from_points(lines: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for line in lines.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (x, y) = line.split_once(',')?;
        for number in [x, y] { bytes.extend(number.trim().parse::<f32>().ok()?.to_le_bytes()); }
        bytes.extend([0; 8]);
    }
    Some(bytes)
}

fn show(element: &Element, depth: usize, xml: &mut String) -> Result<()> {
    let (indent, name) = ("  ".repeat(depth), tag(&element.name));
    let _ = write!(xml, "{indent}<{name}");
    for (attribute, value) in &element.attributes {
        let value = value.show().with_context(|| format!("<{}>, attribute {attribute}", element.name))?;
        let _ = write!(xml, " {}=\"{}\"", tag(attribute), escaped(&value, true));
    }
    if element.inside.is_empty() {
        xml.push_str("/>\n");
        return Ok(());
    }
    if let [Inside::Text(text)] = &element.inside[..] {
        if let Some(text) = shown(text).filter(|text| !text.is_empty()) {
            let _ = writeln!(xml, ">{}</{name}>", escaped(text, false));
            return Ok(());
        }
    }
    xml.push_str(">\n");
    for inside in &element.inside {
        match inside {
            Inside::Element(inner) => show(inner, depth + 1, xml)?,
            Inside::Text(text) => {
                let _ = match shown(text) {
                    None if points(element, text).is_some() => writeln!(xml, "{indent}  <rbf-points>\n{}\n{indent}  </rbf-points>", points(element, text).unwrap_or_default()),
                    Some(text) => writeln!(xml, "{indent}  <rbf-text>{}</rbf-text>", escaped(text, false)),
                    None => writeln!(xml, "{indent}  <rbf-bytes>{}</rbf-bytes>", text.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")),
                };
            }
        }
    }
    let _ = writeln!(xml, "{indent}</{name}>");
    Ok(())
}

/// The file as XML. It is an error if the XML would not become the same file again.
pub fn to_xml(file: &[u8]) -> Result<String> {
    let read = File::read(file)?;
    let version = read.version.map(|version| format!(" version=\"{version}\"")).unwrap_or_default();
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- Made by Nyxara from an RBF0 file. All of it can be changed. -->\n<rbf{version}>\n");
    show(&read.root, 1, &mut xml)?;
    xml.push_str("</rbf>\n");
    let again = apply(&xml).context("the XML cannot be read again")?;
    if let Some(at) = (0..file.len().max(again.len())).find(|at| file.get(*at) != again.get(*at)) {
        bail!("the XML would give another file, from byte {at} on");
    }
    Ok(xml)
}

/// What there is in a file, counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub root: String,
    /// 8 or 4 bytes for a number.
    pub wide: bool,
    pub elements: usize,
    /// Elements that are nothing but a value.
    pub values: usize,
    pub attributes: usize,
    pub names: usize,
    pub texts: usize,
    /// Texts that XML can only have as bytes.
    pub bytes: usize,
    pub deepest: usize,
}

impl Counts {
    pub fn as_json(&self) -> serde_json::Value {
        serde_json::json!({
            "root": self.root, "number_bytes": if self.wide { 8 } else { 4 }, "elements": self.elements, "values": self.values, "attributes": self.attributes,
            "names": self.names, "texts": self.texts, "texts_as_bytes": self.bytes, "deepest": self.deepest,
        })
    }
}

pub fn counts(file: &[u8]) -> Result<Counts> {
    fn count<'a>(element: &'a Element, depth: usize, counts: &mut Counts, names: &mut HashSet<&'a str>) {
        names.insert(&element.name);
        names.extend(element.attributes.iter().map(|(name, _)| &name[..]));
        counts.elements += 1;
        counts.values += usize::from(depth > 1 && element.short().is_some());
        counts.attributes += element.attributes.len();
        counts.deepest = counts.deepest.max(depth);
        for inside in &element.inside {
            match inside {
                Inside::Element(inner) => count(inner, depth + 1, counts, names),
                Inside::Text(text) => {
                    counts.texts += 1;
                    counts.bytes += usize::from(shown(text).is_none() && points(element, text).is_none());
                }
            }
        }
    }
    let read = File::read(file)?;
    let (mut counts, mut names) = (Counts { root: read.root.name.clone(), wide: is_wide(read.version), ..Counts::default() }, HashSet::new());
    count(&read.root, 1, &mut counts, &mut names);
    counts.names = names.len();
    Ok(counts)
}

fn line(node: Node) -> String {
    format!("<{}> in line {}", node.tag_name().name(), node.document().text_pos_at(node.range().start).row)
}

fn text_in(node: Node) -> String {
    node.children().filter(|child| child.is_text()).filter_map(|child| child.text()).collect()
}

fn elements(node: Node<'_, '_>) -> usize {
    node.children().filter(|child| child.is_element()).count()
}

fn parse(node: Node, wide: bool, depth: usize) -> Result<Element> {
    ensure!(depth <= DEEPEST, "{}: more than {DEEPEST} elements are in each other", line(node));
    let attribute = |attribute: roxmltree::Attribute| {
        let value = Value::parse(attribute.value(), wide).with_context(|| format!("{}, attribute {}", line(node), attribute.name()))?;
        Ok((name_of(attribute.name()), value))
    };
    let mut element = Element { name: name_of(node.tag_name().name()), attributes: node.attributes().map(attribute).collect::<Result<_>>()?, inside: Vec::new() };
    let text = text_in(node);
    if elements(node) == 0 {
        if !text.is_empty() {
            element.inside.push(Inside::Text([text.as_bytes(), b"\0"].concat()));
        } else if let [(x, Value::Double(_)), (y, Value::Double(_)), (z, Value::Double(_))] = &element.attributes[..] {
            // a place has the shorter numbers
            if [x, y, z] == ["x", "y", "z"] {
                for (_, value) in &mut element.attributes {
                    if let Value::Double(number) = value {
                        *value = Value::Float(*number as f32);
                    }
                }
            }
        }
        return Ok(element);
    }
    ensure!(text.trim().is_empty(), "{}: a text beside elements has to be in <rbf-text>", line(node));
    for child in node.children().filter(|child| child.is_element()) {
        let plain = || {
            ensure!(child.attributes().len() == 0 && elements(child) == 0, "{} can have text only", line(child));
            Ok(text_in(child))
        };
        element.inside.push(match child.tag_name().name() {
            "rbf-text" => Inside::Text([plain()?.as_bytes(), b"\0"].concat()),
            "rbf-bytes" => {
                let digits: String = plain()?.split_whitespace().collect();
                let pair = |at: usize| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
                let bytes: Option<Vec<u8>> = (0..digits.len()).step_by(2).map(pair).collect();
                Inside::Text(bytes.with_context(|| format!("{} is not made of bytes with two hexadecimal digits each", line(child)))?)
            }
            "rbf-points" => Inside::Text(from_points(&plain()?).with_context(|| format!("{} is not made of lines with two numbers each", line(child)))?),
            name if name.starts_with("rbf-") => bail!("{}: names that start like this are not for elements", line(child)),
            _ => Inside::Element(parse(child, wide, depth + 1)?),
        });
    }
    Ok(element)
}

/// The file that the XML is for.
pub fn apply(xml: &str) -> Result<Vec<u8>> {
    let document = roxmltree::Document::parse(xml).context("this is no XML")?;
    let top = document.root_element();
    ensure!(top.has_tag_name("rbf"), "the XML should start with <rbf>, and starts with <{}>", top.tag_name().name());
    let version = match top.attribute("version") {
        None => None,
        Some("1") => Some(1),
        Some(other) => bail!("the version is {other}: it is 1 for numbers of 8 bytes, or left out for those of 4"),
    };
    ensure!(elements(top) == 1 && text_in(top).trim().is_empty(), "<rbf> has one element inside, and nothing else");
    let root = top.first_element_child().context("<rbf> is empty")?;
    let root = parse(root, is_wide(version), 1)?;
    ensure!(!root.name.starts_with("rbf-"), "<{}> cannot be the first element", root.name);
    ensure!(root.short().is_none(), "<{}> is a value only, and cannot be the first element", root.name);
    File { version, root }.write()
}

#[cfg(test)]
pub mod tests {
    use nyxara_formats::metadata::rbf::*;

    fn element(name: &str, attributes: &[(&str, Value)], inside: Vec<Inside>) -> Element {
        Element { name: name.into(), attributes: attributes.iter().map(|(name, value)| (name.to_string(), value.clone())).collect(), inside }
    }

    fn string(text: &str) -> Value {
        Value::String(text.into())
    }

    /// All there can be, with numbers of 8 bytes or 4.
    pub fn sample(version: Option<u16>) -> Vec<u8> {
        let number = |number: f32| if is_wide(version) { Value::Double(number.into()) } else { Value::Float(number) };
        let value = |name: &str, value: Value| Inside::Element(element(name, &[("value", value)], vec![]));
        let item = Inside::Element(element("Item", &[("key", string("0"))], vec![Inside::Text(b"a < b & \"c\"\r\n\0".to_vec())]));
        let place = [("x", Value::Float(1.0)), ("y", Value::Float(-2.5)), ("z", Value::Float(0.1))];
        let root = element("Root", &[("type", string("int:7")), ("n", Value::Int(-3)), ("f", number(0.25)), ("on", Value::Bool(true)), ("off", Value::Bool(false))], vec![
            item.clone(),
            value("Alpha", Value::Int(255)),
            value("Alpha", number(-1.5)),
            value("Visible", Value::Bool(false)),
            Inside::Element(element("Pos", &place, vec![])),
            Inside::Element(element("Blob", &[("content", string("f32_array"))], vec![Inside::Text(vec![0, 0, 0x20, 0x41, 0])])),
            Inside::Element(element("Mixed", &[], vec![Inside::Text(b"one\0".to_vec()), item, Inside::Text(vec![0])])),
            Inside::Element(element("Empty", &[], vec![])),
        ]);
        File { version, root }.write().unwrap()
    }

    #[test]
    fn a_small_file_byte_by_byte() {
        // <A n="int:2">, a flag B and the text "t" in it, and once more the name n
        let file = b"RBF0\x00\x00\x01\x00A\0\0\0\0\x01\x00\x01\x10\x01\x00n\x02\0\0\0\x02\x20\x01\x00B\xFD\xFF\x02\0\0\0t\0\x01\x30\xFF\xFF";
        let xml = to_xml(file).unwrap();
        let shown = "<rbf>\n  <A n=\"int:2\">\n    <B value=\"bool:true\"/>\n    <rbf-text>t</rbf-text>\n    <n value=\"bool:false\"/>\n  </A>\n</rbf>\n";
        assert!(xml.ends_with(shown), "{xml}");
        assert!(apply(&xml).unwrap() == file);
    }

    #[test]
    fn everything_comes_back() {
        for version in [Some(1), None] {
            let file = sample(version);
            let xml = to_xml(&file).unwrap();
            for part in [
                "type=\"str:int:7\" n=\"int:-3\" f=\"float:0.25\"", "<Visible value=\"bool:false\"/>", "<Pos x=\"float:1.0\" y=\"float:-2.5\" z=\"float:0.1\"/>",
                "<rbf-bytes>00 00 20 41 00</rbf-bytes>", ">a &lt; b &amp; \"c\"&#13;\n</Item>", "<Empty/>",
            ] {
                assert!(xml.contains(part), "{part} in {xml}");
            }
            assert!(apply(&xml).unwrap() == file);
            assert!(to_xml(&[&file[..], b"\0"].concat()).unwrap_err().to_string().contains("1 bytes behind"));
            for length in 0..file.len() {
                assert!(File::read(&file[..length]).is_err());
            }
        }
    }

    #[test]
    fn points_are_numbers() {
        let point = |x: f32, y: f32| [&x.to_le_bytes()[..], &y.to_le_bytes(), &[0; 8]].concat();
        let file = |text: Vec<u8>| File { version: Some(1), root: element("R", &[], vec![Inside::Element(element("Line", &[("content", string("vec2v_array"))], vec![Inside::Text(text)]))]) }.write().unwrap();
        let points = file([point(10.0, 0.1), point(-0.0, 72.5)].concat());
        let xml = to_xml(&points).unwrap();
        assert!(xml.contains("<rbf-points>\n10.0, 0.1\n-0.0, 72.5\n"), "{xml}");
        assert!(apply(&xml.replace("72.5", "3")).unwrap() == file([point(10.0, 0.1), point(-0.0, 3.0)].concat()));
        assert!(apply(&xml.replace("72.5", "x")).unwrap_err().to_string().contains("two numbers"));
        // what would not come back the same stays as bytes
        for other in [[point(f32::NAN, 0.0)].concat(), [1; 16].to_vec(), vec![1; 15]] {
            let xml = to_xml(&file(other.clone())).unwrap();
            assert!(xml.contains("<rbf-bytes>") && counts(&file(other)).unwrap().bytes == 1);
        }
        let right = Counts { root: "Root".into(), wide: true, elements: 10, values: 4, attributes: 14, names: 19, texts: 5, bytes: 1, deepest: 3 };
        assert_eq!(counts(&sample(Some(1))).unwrap(), right);
    }

    #[test]
    fn numbers_that_are_none() {
        for (version, value) in [(Some(1), Value::Double(f64::INFINITY)), (Some(1), Value::Double(f64::from_bits(0x7FF8_0000_0000_0001))), (None, Value::Float(f32::from_bits(0xFFC0_0002)))] {
            let place = ["x", "y", "z"].map(|name| (name, Value::Float(f32::NEG_INFINITY)));
            let file = File { version, root: element("R", &[("a", value)], vec![Inside::Element(element("P", &place, vec![]))]) }.write().unwrap();
            assert!(apply(&to_xml(&file).unwrap()).unwrap() == file);
        }
    }

    #[test]
    fn changes_of_the_xml() {
        let xml = to_xml(&sample(Some(1))).unwrap();
        let new = xml.replace("key=\"0\"", "key=\"a longer text\"").replace("    <Empty/>\n", "<Added kind=\"bool:true\" size=\"int:9\"><Inner>text</Inner></Added>");
        let read = File::read(&apply(&new).unwrap()).unwrap();
        let inner = Inside::Element(element("Inner", &[], vec![Inside::Text(b"text\0".to_vec())]));
        assert_eq!(read.root.inside.last(), Some(&Inside::Element(element("Added", &[("kind", Value::Bool(true)), ("size", Value::Int(9))], vec![inner]))));
        assert_eq!(new.matches("a longer text").count(), 2);

        let narrow = to_xml(&sample(None)).unwrap();
        for (xml, from, to, part) in [
            (&xml, "n=\"int:-3\"", "n=\"int:three\"", "attribute n: \"three\" is no int"),
            (&xml, "n=\"int:-3\"", "n=\"int:9223372036854775808\"", "attribute n"),
            (&xml, "<Empty/>", "<Empty>text<x/></Empty>", "<Empty> in line"),
            (&xml, "<Empty/>", "<rbf-more/>", "<rbf-more> in line"),
            (&xml, "00 00 20 41 00", "00 0", "<rbf-bytes> in line"),
            (&xml, "version=\"1\"", "version=\"9\"", "the version is 9"),
            (&xml, "<rbf version=\"1\">", "<rbf version=\"1\"><a/>", "one element inside"),
            (&narrow, "int:255", "int:99999999999", "<Alpha>: 99999999999 is too large"),
        ] {
            assert!(xml.contains(from));
            let error = format!("{:#}", apply(&xml.replace(from, to)).unwrap_err());
            assert!(error.contains(part), "{error}");
        }
        assert!(apply("<rbf><a value=\"int:1\"/></rbf>").is_err() && apply("<a/>").is_err() && apply("a").is_err());
    }

    #[test]
    fn names_that_xml_cannot_have() {
        assert_eq!(["a:b", "9 lives-", "_x0041_", "_x_é"].map(tag), ["a_x003A_b", "_x0039__x0020_lives_x002D_", "_x005F_x0041_", "_x__x00E9_"]);
        for name in ["a:b", "9 lives-", "_x0041_", "_x005F_x0041_", "__x0041__", "_x_é", "\u{10FFFF}"] {
            assert_eq!(name_of(&tag(name)), name);
        }
        let file = File { version: None, root: element("a:b", &[("_x0041_", Value::Int(1))], vec![]) }.write().unwrap();
        assert!(apply(&to_xml(&file).unwrap()).unwrap() == file);
    }

    #[test]
    fn many_names_and_many_elements() {
        let value = |number: i64| Inside::Element(element(&format!("n{number}"), &[("value", Value::Int(number))], vec![]));
        let file = File { version: Some(1), root: element("R", &[], (0..4200).chain(0..4200).map(value).collect()) }.write().unwrap();
        assert!(apply(&to_xml(&file).unwrap()).unwrap() == file);

        let deep = |count: usize| (1..count).fold(element("E", &[], vec![]), |inner, _| element("E", &[], vec![Inside::Element(inner)]));
        let file = File { version: None, root: deep(DEEPEST) }.write().unwrap();
        assert!(apply(&to_xml(&file).unwrap()).unwrap() == file);
        let file = File { version: None, root: deep(DEEPEST + 1) }.write().unwrap();
        assert!(format!("{:#}", to_xml(&file).unwrap_err()).contains("more than 256"));
        for count in [DEEPEST + 1, 3000] {
            assert!(apply(&format!("<rbf>{}{}</rbf>", "<a>".repeat(count), "</a>".repeat(count))).is_err());
        }
    }

    /// Every such file of the game becomes XML and the same file again: `to_xml` checks it.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn all_files_of_the_game() {
        use rayon::prelude::*;
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let mut count = 0;
        for archive in ctx.archives(&folder).unwrap() {
            // a file with parts would have to be read as a whole, and only those of this type are such files
            let entries: Vec<_> = archive.entries.iter().filter(|entry| !archive.is_archive(entry) && (ctx.ending(entry) == Some("zmt") || entry.size < 1 << 16)).collect();
            count += entries.par_iter().filter(|entry| {
                let Ok(contents) = archive.read(&ctx.exe, entry) else { return false };
                let is = contents.starts_with(MAGIC);
                if is {
                    to_xml(&contents).unwrap_or_else(|error| panic!("{}/{}: {error:#}", archive.label, ctx.name(entry)));
                }
                is
            }).count();
        }
        println!("{count} files");
        assert!(count > 0);
    }
}
