//! Patches: `<file>.patch.json` changes places in a file of the game and leaves the rest of it to other mods.
//!
//! ```json
//! { "sha256": "…", "patches": [
//!     { "xpath": "/root/List", "add": "<Item/>" },
//!     { "offset": 64, "find": "01 00", "replace": "02 00" },
//!     { "find": "some text", "replace": "another", "count": 2 } ] }
//! ```
//!
//! - With `xpath` it changes XML: files that are XML, and the XML that the converter makes of game data. For each
//!   element that the path leads to, `add` puts elements into it at the end, `replace` puts them in its place,
//!   `"remove": true` takes it out and `set` changes its text. A path to an attribute (`…/@name`) goes with `set` and
//!   `remove`. With `expect`, `set` only works if this was the value before.
//! - With `offset` it changes bytes, written in hex. They must be what `find` says.
//! - Otherwise it changes text. It must be there once, or as often as `count` says.
//!
//! `sha256` is the hash of the file that the patch was made for. It is needed for bytes and text, as these may be
//! somewhere else after an update of the game.
//!
//! A path has steps after `/`, or `//` for any depth. A step is the name of an element or `*`, and can have conditions:
//! `[2]`, `[last()]`, `[@name]`, `[@name='value']`, `[child]`, `[child='text']`, `[text()='text']`. Names in game data
//! are hashes often, such as `_0x1234ABCD`. The name itself fits these too.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash::{joaat, joaat_exact};
use nyxara_formats::back::read_text;
use nyxara_formats::{pso, rbf, texttable};
use roxmltree::{Document, Node};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

pub const ENDING: &str = ".patch.json";

/// The file that a patch with this name is for.
pub fn stem(name: &str) -> Option<&str> {
    let (stem, ending) = name.split_at_checked(name.len().checked_sub(ENDING.len())?)?;
    ending.eq_ignore_ascii_case(ENDING).then_some(stem)
}

/// Whether a name or a value of a patch means this one of the XML, which can be the hash of it.
fn fits(wanted: &str, found: &str) -> bool {
    let hash = found.strip_prefix('_').unwrap_or(found).strip_prefix("0x").filter(|digits| digits.len() == 8);
    wanted == found || hash.and_then(|digits| u32::from_str_radix(digits, 16).ok()).is_some_and(|hash| hash == joaat(wanted) || hash == joaat_exact(wanted))
}

#[derive(Debug, PartialEq)]
enum Condition {
    Number(usize),
    Last,
    Attribute(String, Option<String>),
    Child(String, Option<String>),
    Text(String),
}

#[derive(Debug, PartialEq)]
struct Step {
    /// At any depth.
    deep: bool,
    /// None for `*`.
    name: Option<String>,
    conditions: Vec<Condition>,
}

/// A path in XML, and the attribute at its end if there is one.
#[derive(Debug, PartialEq)]
struct Route {
    steps: Vec<Step>,
    attribute: Option<String>,
}

/// Reads a path from the front.
struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn has(&mut self, text: &str) -> bool {
        let rest = self.0.strip_prefix(text);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    fn name(&mut self) -> Result<String> {
        let end = self.0.find(|letter: char| letter.is_whitespace() || "/[]()=@*'\"".contains(letter)).unwrap_or(self.0.len());
        let (name, rest) = self.0.split_at(end);
        ensure!(!name.is_empty(), "there is no name before {:?}", self.0);
        self.0 = rest;
        Ok(name.into())
    }

    /// The value after a `=`, if there is one.
    fn value(&mut self) -> Result<Option<String>> {
        self.0 = self.0.trim_start();
        if !self.has("=") {
            return Ok(None);
        }
        self.0 = self.0.trim_start();
        let mark = self.0.chars().next().filter(|mark| "'\"".contains(*mark)).context("a value has to be in quotes")?;
        let (value, rest) = self.0[1..].split_once(mark).context("a quote is not closed")?;
        self.0 = rest;
        Ok(Some(value.into()))
    }

    fn condition(&mut self) -> Result<Condition> {
        self.0 = self.0.trim_start();
        let condition = if self.has("@") {
            Condition::Attribute(self.name()?, self.value()?)
        } else if self.has("last()") {
            Condition::Last
        } else if self.has("text()") {
            Condition::Text(self.value()?.context("text() has to be compared with something")?)
        } else {
            let name = self.name()?;
            match name.parse() {
                Ok(0) => bail!("the first element has the number 1"),
                Ok(number) => Condition::Number(number),
                Err(_) => Condition::Child(name, self.value()?),
            }
        };
        self.0 = self.0.trim_start();
        ensure!(self.has("]"), "a condition cannot have {:?}", self.0);
        Ok(condition)
    }
}

impl Route {
    fn read(path: &str) -> Result<Route> {
        let mut reader = Reader(path);
        let mut route = Route { steps: Vec::new(), attribute: None };
        while !reader.0.is_empty() {
            ensure!(reader.has("/"), "a step starts with /, not {:?}", reader.0);
            let deep = reader.has("/");
            if !deep && !route.steps.is_empty() && reader.has("@") {
                route.attribute = Some(reader.name()?);
                ensure!(reader.0.is_empty(), "nothing can follow an attribute");
                break;
            }
            let name = if reader.has("*") { None } else { Some(reader.name()?) };
            let mut conditions = Vec::new();
            while reader.has("[") {
                conditions.push(reader.condition()?);
            }
            route.steps.push(Step { deep, name, conditions });
        }
        ensure!(!route.steps.is_empty(), "the path is empty");
        Ok(route)
    }

    /// The elements it leads to, in the order of the file.
    fn follow<'a, 'input>(&self, document: &'a Document<'input>) -> Vec<Node<'a, 'input>> {
        self.steps.iter().fold(vec![document.root()], |from, step| {
            let parents: Vec<Node> = if step.deep { from.iter().flat_map(Node::descendants).collect() } else { from };
            let mut found: Vec<Node> = parents.into_iter().flat_map(|parent| step.choose(parent)).collect();
            found.sort();
            found.dedup();
            found
        })
    }
}

fn text(node: &Node) -> String {
    node.children().filter(Node::is_text).filter_map(|part| part.text()).collect::<String>().trim().into()
}

impl Step {
    /// The children that this step goes to.
    fn choose<'a, 'input>(&self, parent: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
        let named = |node: &Node| self.name.as_ref().is_none_or(|name| fits(name, node.tag_name().name()));
        let mut found: Vec<Node> = parent.children().filter(|child| child.is_element() && named(child)).collect();
        for condition in &self.conditions {
            let has = |value: &Option<String>, found: &str| value.as_ref().is_none_or(|value| fits(value, found));
            match condition {
                // these two count what the conditions before them left
                Condition::Number(number) => found = found.get(number - 1).copied().into_iter().collect(),
                Condition::Last => drop(found.drain(..found.len().saturating_sub(1))),
                Condition::Text(value) => found.retain(|node| fits(value, &text(node))),
                Condition::Attribute(name, value) => found.retain(|node| node.attributes().any(|attribute| fits(name, attribute.name()) && has(value, attribute.value()))),
                Condition::Child(name, value) => {
                    found.retain(|node| node.children().any(|child| child.is_element() && fits(name, child.tag_name().name()) && has(value, &text(&child))));
                }
            }
        }
        found
    }
}

/// What a patch does with XML.
enum Action<'a> {
    Add(&'a str),
    Replace(&'a str),
    Remove,
    Set(&'a str, Option<&'a str>),
}

enum Patch<'a> {
    Xml(&'a str, Action<'a>),
    Bytes(usize, Vec<u8>, Vec<u8>),
    Text(&'a str, &'a str, usize),
}

fn hex(text: &str) -> Result<Vec<u8>> {
    let digits: Vec<u32> = text.chars().filter(|letter| !letter.is_whitespace()).map(|letter| letter.to_digit(16)).collect::<Option<_>>().with_context(|| format!("{text:?} is not in hex"))?;
    ensure!(digits.len() % 2 == 0, "{text:?} has half a byte");
    Ok(digits.chunks(2).map(|pair| (16 * pair[0] + pair[1]) as u8).collect())
}

impl<'a> Patch<'a> {
    fn read(said: &'a Value) -> Result<Patch<'a>> {
        let maybe = |key: &str| said.get(key).map(|value| value.as_str().with_context(|| format!("{key} has to be text"))).transpose();
        let text = |key: &str| maybe(key)?.with_context(|| format!("{key} is missing"));
        let number = |key: &str| said.get(key).map(|value| value.as_u64().with_context(|| format!("{key} has to be a number"))).transpose();
        if let Some(path) = maybe("xpath")? {
            let removes = match said.get("remove") {
                None => None,
                Some(Value::Bool(true)) => Some(Action::Remove),
                Some(_) => bail!("remove can only be true"),
            };
            let actions = [maybe("add")?.map(Action::Add), maybe("replace")?.map(Action::Replace), removes, match maybe("set")? {
                Some(value) => Some(Action::Set(value, maybe("expect")?)),
                None => None,
            }];
            let mut actions = actions.into_iter().flatten();
            let action = actions.next().context("it has to say one of add, replace, remove and set")?;
            ensure!(actions.next().is_none(), "it can say only one of add, replace, remove and set");
            return Ok(Patch::Xml(path, action));
        }
        ensure!(said.get("find").is_some(), "it has to say xpath, or find and replace");
        match number("offset")? {
            Some(offset) => {
                let [old, new] = [hex(text("find")?)?, hex(text("replace")?)?];
                ensure!(old.len() == new.len(), "find has {} bytes, but replace {}", old.len(), new.len());
                Ok(Patch::Bytes(offset as usize, old, new))
            }
            None => {
                let old = text("find")?;
                ensure!(!old.is_empty(), "find is empty");
                Ok(Patch::Text(old, text("replace")?, number("count")?.unwrap_or(1) as usize))
            }
        }
    }
}

fn escaped(text: &str) -> String {
    [("&", "&amp;"), ("<", "&lt;"), (">", "&gt;"), ("\"", "&quot;")].iter().fold(text.into(), |text, (letter, name)| text.replace(letter, name))
}

/// Elements that are given one after another: the text of each.
fn elements(xml: &str) -> Result<Vec<String>> {
    let around = format!("<all>{xml}</all>");
    let document = Document::parse(&around).context("what it puts in is not XML")?;
    let all: Vec<String> = document.root_element().children().filter(Node::is_element).map(|element| around[element.range()].into()).collect();
    ensure!(!all.is_empty(), "what it puts in has no element");
    Ok(all)
}

/// Where the tag at the start of an element ends, and where the one at its end begins. These are the same place for
/// an element that has only one tag.
fn inside(xml: &str, element: &Node) -> Range<usize> {
    let whole = element.range();
    let mut quote = None;
    let end = xml[whole.clone()].char_indices().find(|(_, letter)| {
        match (quote, letter) {
            (None, '>') => return true,
            (None, '"' | '\'') => quote = Some(*letter),
            (Some(mark), _) if mark == *letter => quote = None,
            _ => {}
        }
        false
    });
    let start = end.map_or(whole.end, |(at, _)| whole.start + at + 1);
    if start == whole.end { start..start } else { start..xml[..whole.end].rfind("</").unwrap_or(start) }
}

/// Puts `new` into an element, before the part `rest` of what is inside it.
fn put(xml: &str, element: &Node, place: Range<usize>, new: String) -> (Range<usize>, String) {
    if !xml[element.range()].ends_with("/>") || inside(xml, element).start != element.range().end {
        return (place, new);
    }
    // it has one tag only, so it gets two
    let tag = &xml[element.range()];
    let name = tag[1..].split(|letter: char| letter.is_whitespace() || letter == '/').next().unwrap_or_default();
    (element.range().end - 2..element.range().end, format!(">{new}</{name}>"))
}

/// Does what a patch says with XML. With `counted`, the attribute `n` of a list is the number of its items.
fn change(xml: &str, path: &str, action: &Action, counted: bool) -> Result<String> {
    let document = Document::parse(xml)?;
    let route = Route::read(path)?;
    let found = route.follow(&document);
    ensure!(!found.is_empty(), "it leads to nothing");
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    // how many children elements get, or lose
    let mut more = BTreeMap::<Node, isize>::new();
    let expected = |value: &str, wanted: &Option<&str>| {
        ensure!(wanted.is_none_or(|wanted| wanted == value), "it should be {:?}, but is {value:?}", wanted.unwrap_or_default());
        Ok(())
    };
    for element in &found {
        let name = element.tag_name().name();
        if let Some(wanted) = &route.attribute {
            let attribute = element.attributes().find(|attribute| fits(wanted, attribute.name()));
            match (action, attribute) {
                (Action::Set(value, old), Some(attribute)) => {
                    expected(attribute.value(), old)?;
                    edits.push((attribute.range_value(), escaped(value)));
                }
                (Action::Set(value, None), None) => {
                    let start = element.range().start;
                    let end = xml[start + 1..].find(|letter: char| letter.is_whitespace() || "/>".contains(letter)).map_or(start, |length| start + 1 + length);
                    edits.push((end..end, format!(" {wanted}=\"{}\"", escaped(value))));
                }
                (Action::Remove, Some(attribute)) => edits.push((xml[..attribute.range().start].trim_end().len()..attribute.range().end, String::new())),
                (Action::Set(..) | Action::Remove, None) => bail!("<{name}> has no attribute {wanted}"),
                _ => bail!("with an attribute it can only set and remove"),
            }
            continue;
        }
        let parent = element.parent_element();
        let is_blank = |node: &Node| node.is_text() && node.text().is_some_and(|text| text.trim().is_empty());
        match action {
            Action::Add(new) => {
                let new = elements(new)?;
                *more.entry(*element).or_default() += new.len() as isize;
                // each goes on a line of its own if the others have one
                let line = element.last_element_child().and_then(|last| last.prev_sibling()).filter(is_blank).map_or("", |line| &xml[line.range()]);
                let inside = inside(xml, element);
                let end = inside.start + xml[inside].trim_end().len();
                edits.push(put(xml, element, end..end, new.iter().flat_map(|new| [line, new]).collect()));
            }
            Action::Replace(new) => {
                let new = elements(new)?;
                *more.entry(parent.context("the first element cannot be replaced")?).or_default() += new.len() as isize - 1;
                edits.push((element.range(), new.concat()));
            }
            Action::Remove => {
                *more.entry(parent.context("the first element cannot be removed")?).or_default() -= 1;
                let line = element.prev_sibling().filter(is_blank);
                edits.push((line.unwrap_or(*element).range().start..element.range().end, String::new()));
            }
            Action::Set(value, old) => {
                ensure!(element.first_element_child().is_none(), "<{name}> has elements, so it is no text that could be set");
                expected(&text(element), old)?;
                edits.push(put(xml, element, inside(xml, element), escaped(value)));
            }
        }
    }
    for (list, more) in more.into_iter().filter(|_| counted) {
        if let Some(count) = list.attribute_node("n") {
            let now = list.children().filter(Node::is_element).count() as isize + more;
            edits.push((count.range_value(), now.to_string()));
        }
    }

    // a change of something in an element that goes as a whole is not needed
    edits.sort_by_key(|(place, _)| (place.start, Reverse(place.end)));
    let (mut out, mut at) = (String::with_capacity(xml.len()), 0);
    for (place, new) in edits {
        if place.start >= at {
            out += &xml[at..place.start];
            out += &new;
            at = place.end;
        }
    }
    Ok(out + &xml[at..])
}

const MARK: &str = "\u{FEFF}";

/// What the converter makes XML of, and back.
enum Form {
    Data,
    Rbf,
    /// A file that is XML itself.
    Xml,
}

impl Form {
    fn of(contents: &[u8]) -> Result<Form> {
        let is_xml = || std::str::from_utf8(contents).is_ok_and(|text| text.trim_start_matches(MARK).trim_start().starts_with('<'));
        if contents.starts_with(b"PSIN") || texttable::is_table(contents) {
            ensure!(!matches!(texttable::entries(contents), Ok(Some(_))), "texts are changed with a .json file, which can be there for several mods as well");
            Ok(Form::Data)
        } else if contents.starts_with(rbf::MAGIC) {
            Ok(Form::Rbf)
        } else if is_xml() {
            Ok(Form::Xml)
        } else {
            bail!("the file is no XML and the converter makes none of it, so only its bytes can be changed")
        }
    }

    fn to_xml(&self, contents: &[u8], first: u64) -> Result<String> {
        match self {
            Form::Data => pso::to_xml(contents, first, &pso::no_words)?.context("the converter makes no XML of this file"),
            Form::Rbf => rbf::to_xml(contents),
            Form::Xml => Ok(String::from_utf8_lossy(contents).into_owned()),
        }
    }

    fn back(&self, contents: &[u8], first: u64, xml: String) -> Result<Vec<u8>> {
        match self {
            Form::Data => pso::apply(contents, first, &xml),
            Form::Rbf => rbf::apply(&xml),
            Form::Xml => Ok(xml.into_bytes()),
        }
    }
}

/// Changes the file `name` as the patch in `file` says. `original` is what the patch can have been made for: the game's
/// own file, or that of a mod which replaces all of it. `first` is the length of its first block.
pub fn apply(file: &Path, name: &str, original: &[u8], first: u64, contents: Vec<u8>) -> Result<Vec<u8>> {
    let read = || {
        let said: Value = serde_json::from_str(&read_text(file)?)?;
        let list = said["patches"].as_array().context("it has no list \"patches\"")?;
        let patches = list.iter().enumerate().map(|(number, patch)| Patch::read(patch).with_context(|| format!("the patch {}", number + 1))).collect::<Result<Vec<_>>>()?;
        let hash: String = Sha256::digest(original).iter().map(|byte| format!("{byte:02x}")).collect();
        match said["sha256"].as_str() {
            Some(wanted) => ensure!(wanted.eq_ignore_ascii_case(&hash), "it was made for another {name}. Either the game was updated since, or another mod replaces this file. The SHA-256 is {hash} now, not {wanted}"),
            None => ensure!(patches.iter().all(|patch| matches!(patch, Patch::Xml(..))), "to change bytes or text, it has to say which {name} it is for: \"sha256\": \"{hash}\""),
        }
        run(&patches, name, original, first, contents)
    };
    read().with_context(|| file.display().to_string())
}

fn run(patches: &[Patch], name: &str, original: &[u8], first: u64, mut contents: Vec<u8>) -> Result<Vec<u8>> {
    let mut patches = patches.iter().enumerate().peekable();
    while let Some((number, patch)) = patches.next() {
        let place = || format!("the patch {}", number + 1);
        match patch {
            Patch::Xml(path, action) => {
                let form = Form::of(&contents).with_context(|| format!("{}: {name}", place()))?;
                // what the file grew by is in its first block
                let first = if first > 0 { (first + contents.len() as u64).saturating_sub(original.len() as u64) } else { 0 };
                let mut xml = form.to_xml(&contents, first).with_context(place)?;
                let mut next = (number, *path, action);
                loop {
                    let (number, path, action) = next;
                    let counted = matches!(form, Form::Data);
                    xml = change(&xml, path, action, counted).with_context(|| format!("the patch {}: {path}", number + 1))?;
                    // all that follow and change XML too, before it is written back
                    match patches.next_if(|(_, patch)| matches!(patch, Patch::Xml(..))) {
                        Some((number, Patch::Xml(path, action))) => next = (number, path, action),
                        _ => break,
                    }
                }
                contents = form.back(&contents, first, xml).with_context(|| format!("the changed {name}"))?;
            }
            Patch::Bytes(at, old, new) => {
                let length = contents.len();
                let there = at.checked_add(old.len()).and_then(|end| contents.get_mut(*at..end)).with_context(|| format!("{}: {name} has only {length} bytes", place()))?;
                ensure!(there == old, "{}: at {at} there is {there:02X?}, not {old:02X?}", place());
                there.copy_from_slice(new);
            }
            Patch::Text(old, new, count) => {
                let text = std::str::from_utf8(&contents).ok().with_context(|| format!("{}: {name} is no text, so an offset is needed", place()))?;
                let there = text.matches(old).count();
                ensure!(there == *count, "{}: {old:?} is there {there} times, not {count}", place());
                contents = text.replace(old, new).into_bytes();
            }
        }
    }
    Ok(contents)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::metadata::patch::*;
    use serde_json::json;

    const LIST: &str = "<?xml version=\"1.0\"?>\n<!-- a list -->\n<root>\n  <List n=\"1\">\n    <Item type='A'><Name>one</Name></Item>\n  </List>\n  <Other k = \"v\">x</Other>\n  <None/>\n</root>\n";

    fn changed(xml: &str, patch: Value) -> Result<String> {
        match Patch::read(&patch)? {
            Patch::Xml(path, action) => change(xml, path, &action, true),
            _ => bail!("not for XML"),
        }
    }

    fn why<T>(result: Result<T>) -> String {
        format!("{:#}", result.err().expect("an error"))
    }

    #[test]
    fn elements_come_and_go() {
        let list = |inside: &str| LIST.replace("n=\"1\">\n    <Item type='A'><Name>one</Name></Item>\n", inside);
        let one = "    <Item type='A'><Name>one</Name></Item>\n";
        let two = changed(LIST, json!({ "xpath": "/root/List", "add": " <Item/> <Item a='1'>2</Item>" })).unwrap();
        assert_eq!(two, list(&format!("n=\"3\">\n{one}    <Item/>\n    <Item a='1'>2</Item>\n")));
        assert_eq!(changed(&two, json!({ "xpath": "//Item[1]", "remove": true })).unwrap(), list("n=\"2\">\n    <Item/>\n    <Item a='1'>2</Item>\n"));
        assert_eq!(changed(&two, json!({ "xpath": "//Item", "remove": true })).unwrap(), list("n=\"0\">\n"));
        assert_eq!(changed(LIST, json!({ "xpath": "/*/List/*[Name='one']", "replace": "<A/><B/>" })).unwrap(), list("n=\"2\">\n    <A/><B/>\n"));
        // one with a single tag
        assert!(changed(LIST, json!({ "xpath": "//None", "add": "<A/>" })).unwrap().contains("  <None><A/></None>\n"));
        // the second is in the first, so it goes with it
        assert_eq!(changed("<r><a>1<a>2</a></a><a/></r>", json!({ "xpath": "//a", "remove": true })).unwrap(), "<r></r>");
        assert_eq!(changed("<r><a n='1'><a n='0'></a></a></r>", json!({ "xpath": "//a", "add": "<b/>" })).unwrap(), "<r><a n='2'><a n='1'><b/></a><b/></a></r>");
    }

    #[test]
    fn texts_and_attributes() {
        let set = |path: &str, value: &str| changed(LIST, json!({ "xpath": path, "set": value }));
        assert_eq!(set("//Other/@k", "w & \"q\"").unwrap(), LIST.replace("\"v\"", "\"w &amp; &quot;q&quot;\""));
        assert_eq!(set("//Other", "<y>").unwrap(), LIST.replace(">x<", ">&lt;y&gt;<"));
        assert_eq!(set("//None", "y").unwrap(), LIST.replace("<None/>", "<None>y</None>"));
        assert_eq!(set("//None/@new", "5").unwrap(), LIST.replace("<None/>", "<None new=\"5\"/>"));
        assert_eq!(changed(LIST, json!({ "xpath": "//Item[last()]/@type", "remove": true })).unwrap(), LIST.replace(" type='A'", ""));
        assert!(why(set("//List", "b")).contains("has elements"));
        let expected = |path: &str, old: &str| changed(LIST, json!({ "xpath": path, "set": "z", "expect": old }));
        assert!(expected("//Other", "x").is_ok() && expected("//Other/@k", "v").is_ok());
        assert!(why(expected("//Other", "y")).contains("should be \"y\", but is \"x\"") && why(expected("//None/@k", "v")).contains("no attribute k"));
    }

    #[test]
    fn paths() {
        let xml = "<r><i k='1'>a</i><i k='2'>b<c>5</c></i><j><i>a</i></j></r>";
        let document = Document::parse(xml).unwrap();
        let found = |path: &str| Route::read(path).unwrap().follow(&document).iter().map(|node| node.range().start).collect::<Vec<_>>();
        let [first, second, third] = [3, 17, 42];
        assert_eq!(found("/r/i"), [first, second]);
        assert_eq!(found("//i"), [first, second, third]);
        // a number counts the children of each parent
        assert_eq!(found("//i[1]"), [first, third]);
        assert_eq!([found("//i[last()]"), found("//i[text()='a']")], [[second, third], [first, third]]);
        assert_eq!([found("//i[c]"), found("//i[ c = '5' ]"), found("//i[@k][2]"), found("/*/*[@k=\"2\"]")], [[second]; 4]);
        assert!([found("//i[c='6']"), found("/i"), found("//i[@k='3']"), found("//i[7]")].iter().all(Vec::is_empty));
        // hashes
        let hashed = format!("<_0x{:08X} type=\"0x{:08X}\"/>", joaat("CThing"), joaat("health"));
        assert_eq!(changed(&hashed, json!({ "xpath": "/CThing[@type='health']", "set": "200" })).unwrap().matches(">200<").count(), 1);
        for path in ["root", "", "/", "/root[", "/root[@k=v]", "/root/@k/x", "/@k", "/root[contains(a)]", "/root[0]", "/a[b/c='1']", "/a[@k='1]", "/a[text()]"] {
            assert!(Route::read(path).is_err(), "{path}");
        }
    }

    #[test]
    fn patches_that_say_nonsense() {
        let why = |patch: Value| why(changed(LIST, patch));
        assert!(why(json!({ "xpath": "/root/Nope", "remove": true })).contains("leads to nothing"));
        assert!(why(json!({ "xpath": "/root", "remove": true })).contains("cannot be removed") && why(json!({ "xpath": "/root", "replace": "<a/>" })).contains("cannot be replaced"));
        assert!(why(json!({ "xpath": "//Other", "add": "<a/>", "set": "b" })).contains("only one of") && why(json!({ "xpath": "//Other" })).contains("one of add"));
        assert!(why(json!({ "xpath": "//Other", "add": "text" })).contains("no element") && why(json!({ "xpath": "//Other", "add": "<a>" })).contains("not XML"));
        assert!(why(json!({ "xpath": "//Other/@k", "add": "<a/>" })).contains("only set and remove") && why(json!({ "xpath": 5 })).contains("has to be text"));
        assert!(why(json!({ "xpath": "//Other", "remove": 1 })).contains("can only be true") && why(json!({})).contains("xpath, or find"));
    }

    #[test]
    fn bytes_and_text() {
        let folder = nyxara_core::testing::Folder::new();
        let original = b"ABCD hello hello";
        let hash: String = Sha256::digest(original).iter().map(|byte| format!("{byte:02X}")).collect();
        let with = |said: Value, name: &str, contents: &[u8]| {
            let file = folder.file("a.patch.json", format!("{MARK}{said}").as_bytes());
            apply(&file, name, contents, 0, contents.to_vec())
        };
        let patches = json!([{ "offset": 1, "find": "42 43", "replace": "6263" }, { "find": "hello", "replace": "hi", "count": 2 }]);
        let said = json!({ "sha256": hash, "patches": patches });
        assert_eq!(with(said.clone(), "x", original).unwrap(), b"AbcD hi hi");
        let error = why(with(said, "x.meta", b"ABCD hullo"));
        assert!(error.contains("made for another x.meta") && error.contains("a.patch.json"), "{error}");
        let lower = hash.to_ascii_lowercase();
        assert!(why(with(json!({ "patches": patches }), "x", original)).contains(&format!("\"sha256\": \"{lower}\"")));
        let one = |patch: Value| why(with(json!({ "sha256": hash, "patches": [patch] }), "x", original));
        assert!(one(json!({ "offset": 0, "find": "00", "replace": "01" })).contains("the patch 1: at 0 there is [41], not [00]"));
        assert!(one(json!({ "offset": 15, "find": "6F 00", "replace": "00 00" })).contains("only 16 bytes") && one(json!({ "offset": 0, "find": "4", "replace": "4" })).contains("half a byte"));
        assert!(one(json!({ "offset": 0, "find": "41", "replace": "" })).contains("find has 1 bytes") && one(json!({ "find": "hello", "replace": "" })).contains("2 times, not 1"));
        assert!(one(json!({ "xpath": "/a", "remove": true })).contains("only its bytes"));
        assert_eq!([stem("a/b.PATCH.json"), stem("a/b.json"), stem("ä.json")], [Some("a/b"), None, None]);
    }

    /// Two mods add to the same list, in a file that is XML and in one that is not.
    #[test]
    fn mods_together() {
        let folder = nyxara_core::testing::Folder::new();
        let add = |name: &str| folder.file(&format!("{name}.patch.json"), json!({ "patches": [{ "xpath": "//List", "add": format!("<{name}/>") }] }).to_string().as_bytes());
        let [first, second] = ["First", "Second"].map(add);
        let xml = "\u{FEFF}<r><List n=\"5\"><Item/></List></r>";
        let both = |contents: &[u8]| apply(&second, "x", contents, 0, apply(&first, "x", contents, 0, contents.to_vec()).unwrap()).unwrap();
        // in a file that is XML itself, n can mean anything
        assert_eq!(both(xml.as_bytes()), xml.replace("<Item/>", "<Item/><First/><Second/>").into_bytes());
        let data = rbf::apply("<rbf><r><List><Item/></List></r></rbf>").unwrap();
        let shown = rbf::to_xml(&both(&data)).unwrap();
        assert!(shown.find("<Item").unwrap() < shown.find("<First").unwrap() && shown.find("<First").unwrap() < shown.find("<Second").unwrap(), "{shown}");
        let texts = texttable::making::table();
        assert!(why(apply(&first, "x", &texts, 0, texts.clone())).contains("with a .json file"));
    }

    /// A copy of a thing is added to a map, and two entries to the menu of the map.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn lists_of_the_game() {
        let Some((game, ctx)) = nyxara_core::testing::game() else { return };
        let folder = nyxara_core::testing::Folder::new();
        let read = |path: &str| {
            let (archive, entry) = ctx.open(&format!("{}/{path}", game.display())).unwrap();
            let entry = entry.unwrap();
            (archive.read(&ctx.exe, &entry).unwrap(), entry.first)
        };
        let (map, first) = read("levels.rpf/levels/americas/map/environment/island_01/city/suburbs_south/ss_metadata.rpf/ss_07_hd_11_104_154.zmap");
        let xml = pso::to_xml(&map, first, &pso::no_words).unwrap().unwrap();
        let document = Document::parse(&xml).unwrap();
        let item = &xml[Route::read("/*/_0xCCAB9307/Item[1]").unwrap().follow(&document)[0].range()];
        let file = folder.file("a.patch.json", json!({ "patches": [{ "xpath": "/*/_0xCCAB9307", "add": item }] }).to_string().as_bytes());
        let new = apply(&file, "map", &map, first, map.clone()).unwrap();
        let shown = pso::to_xml(&new, first + (new.len() - map.len()) as u64, &pso::no_words).unwrap().unwrap();
        assert!(new.len() > map.len() && xml.contains("<_0xCCAB9307 n=\"30\">") && shown.contains("<_0xCCAB9307 n=\"31\">"));
        assert_eq!(shown.matches(item.lines().nth(1).unwrap().trim()).count(), 2);

        let (menu, _) = read("data.rpf/data/ui/ui_content.rpf/map_scripted/screens/map_scripted_main.zmt");
        let new = ["A", "B"].into_iter().fold(menu.clone(), |contents, name| {
            let item = format!("<Item type=\"UIText\"><Name>TXT_{name}</Name><Text>PROG_WEAPONS</Text></Item>");
            let said = json!({ "patches": [{ "xpath": "//Item[Name='SP_Index']/Children", "add": item }] });
            apply(&folder.file("b.patch.json", said.to_string().as_bytes()), "menu", &menu, 0, contents).unwrap()
        });
        let shown = rbf::to_xml(&new).unwrap();
        let places = ["BRF_INDX_OBJ", "<Name>TXT_A</Name>", "<Name>TXT_B</Name>"].map(|text| shown.find(text).unwrap());
        assert!(places.is_sorted() && shown.matches("<Item").count() == rbf::to_xml(&menu).unwrap().matches("<Item").count() + 2);
    }
}
