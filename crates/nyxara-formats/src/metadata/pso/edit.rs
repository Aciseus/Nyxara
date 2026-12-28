//! XML back into the file it was made from. The file keeps everything the XML does not show; elements are matched by
//! their place, so the XML must have those of the file, except for items added to lists or marked `delete="1"`.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash::{joaat, joaat_exact};
use nyxara_formats::metadata::pso::grow::File;
use nyxara_formats::metadata::pso::tree::{Array, Part, What};
use nyxara_formats::metadata::pso::xml::tag;
use nyxara_formats::metadata::pso::{no_words, Layout};
use roxmltree::{Document, Node, NodeId};
use std::collections::HashSet;

/// Why XML does not go into a file: its elements are not those of the file.
#[derive(Debug)]
pub struct Unlike(String);

impl std::fmt::Display for Unlike {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "{}. Only values can be changed, and the number of items of a list; convert the file again to see how it is", self.0)
    }
}

impl std::error::Error for Unlike {}

macro_rules! unlike {
    ($($text:tt)*) => { return Err(Unlike(format!($($text)*)).into()) };
}

/// The contents of the file `bytes` (or of a resource with a first block of `first` bytes) with what `xml` says. A
/// resource gets longer in its first block only.
pub fn apply(bytes: &[u8], first: u64, xml: &str) -> Result<Vec<u8>> {
    let document = Document::parse(xml).context("this is no XML")?;
    let mut given = Given { document: &document, gone: HashSet::new() };
    let mut file = File { bytes: bytes.to_vec(), first: first as usize };

    let mut cuts = Vec::new();
    let (tree, _) = root(&file.layout()?, given.document)?;
    given.cuts(&tree, document.root_element(), &mut cuts)?;
    for Cut { array, items, element } in cuts {
        file.shorten(&array, &items).with_context(|| given.about(element))?;
    }

    // one list at a time, since the others move
    let mut done = HashSet::new();
    loop {
        let (tree, _) = root(&file.layout()?, given.document)?;
        let mut last = None;
        given.longer(&tree, document.root_element(), &mut last)?;
        let Some((array, more, element)) = last else { break };
        ensure!(done.insert(element.id()), "{}: its new items are not there", given.about(element));
        if array.count == 0 {
            unlike!("{}: the list is empty in the file, so it has no item that a new one could be made from", given.about(element));
        }
        file.lengthen(&array, more).with_context(|| given.about(element))?;
    }

    let mut out = file.bytes.clone();
    let layout = file.layout()?;
    given.values(&layout, &root(&layout, given.document)?.0, document.root_element(), &mut out)?;
    let mut new = File { bytes: out, first: file.first };
    if new.bytes != bytes {
        new.seal();
    }
    Ok(new.bytes)
}

/// The tree of a file, if the XML says that it was made from the same root.
fn root(layout: &Layout, document: &Document) -> Result<(Part, usize)> {
    let (tree, block) = layout.tree()?.context("this file has no values that XML could change")?;
    match document.root_element().attribute("block") {
        Some(given) if given == block.to_string() => Ok((tree, block)),
        Some(given) => unlike!("The XML is about block {given}, but the root of the file is block {block}"),
        None => unlike!("The first element of the XML has no `block`"),
    }
}

/// Items to take out of a list.
struct Cut<'x> {
    array: Array,
    items: Vec<usize>,
    element: Node<'x, 'x>,
}

struct Given<'x> {
    document: &'x Document<'x>,
    /// Items that are taken out already.
    gone: HashSet<NodeId>,
}

fn is_marked(element: &Node) -> bool {
    matches!(element.attribute("delete"), Some("1" | "true"))
}

/// Whether `text` is the name with this hash, or the hash itself.
fn is_name(text: &str, hash: u32) -> bool {
    joaat(text) == hash || joaat_exact(text) == hash || text.eq_ignore_ascii_case(&tag(hash, &no_words))
}

impl<'x> Given<'x> {
    fn about(&self, element: Node) -> String {
        format!("<{}> in line {}", element.tag_name().name(), self.document.text_pos_at(element.range().start).row)
    }

    fn inside(&self, element: Node<'x, 'x>) -> Vec<Node<'x, 'x>> {
        element.children().filter(|child| child.is_element() && !self.gone.contains(&child.id())).collect()
    }

    /// The parts of `part` and the elements for them, as far as both go.
    fn pairs<'t>(&self, part: &'t Part, element: Node<'x, 'x>) -> impl Iterator<Item = (&'t Part, Node<'x, 'x>)> {
        let parts: &[Part] = match &part.what {
            What::Record { parts, .. } => parts,
            What::List { items, .. } => items,
            _ => &[],
        };
        parts.iter().zip(self.inside(element))
    }

    /// Finds the items marked to be taken out, those furthest inside first: what is outside moves them.
    fn cuts(&mut self, part: &Part, element: Node<'x, 'x>, cuts: &mut Vec<Cut<'x>>) -> Result<()> {
        let inside = self.inside(element);
        for (part, element) in self.pairs(part, element).collect::<Vec<_>>() {
            if !is_marked(&element) {
                self.cuts(part, element, cuts)?;
            }
        }
        let marked: Vec<usize> = (0..inside.len()).filter(|number| is_marked(&inside[*number])).collect();
        let Some(&last) = marked.last() else { return Ok(()) };
        let What::List { items, array } = &part.what else { bail!("{}: only an item of a list can be deleted", self.about(inside[last])) };
        let array = array.with_context(|| format!("{}: a list of fixed length cannot lose items", self.about(element)))?;
        ensure!(last < items.len(), "{}: this item is new, so there is nothing to delete", self.about(inside[last]));
        self.gone.extend(marked.iter().map(|number| inside[*number].id()));
        cuts.push(Cut { array, items: marked, element });
        Ok(())
    }

    /// Finds the last list for which the XML has more items than the file.
    fn longer(&self, part: &Part, element: Node<'x, 'x>, last: &mut Option<(Array, usize, Node<'x, 'x>)>) -> Result<()> {
        if let What::List { items, array: Some(array) } = &part.what {
            let given = self.inside(element).len();
            if given < items.len() {
                unlike!("{} has {given} items, and the file has {}. To take one out, leave it there with delete=\"1\"", self.about(element), items.len());
            }
            if given > items.len() {
                // the item itself can be a link: what it leads to is copied
                let shared = items.last().is_some_and(|item| match &item.what {
                    What::Record { linked: true, parts, .. } => parts.iter().any(Part::leads_elsewhere),
                    _ => item.leads_elsewhere(),
                });
                if shared {
                    unlike!("{}: its items have lists or links of their own, so they cannot be copied yet", self.about(element));
                }
                *last = Some((*array, given - items.len(), element));
            }
        }
        self.pairs(part, element).try_for_each(|(part, element)| self.longer(part, element, last))
    }

    /// Writes the values of the XML into `out`, a copy of the file. Everything else must be as the file has it.
    fn values(&self, layout: &Layout, part: &Part, element: Node<'x, 'x>, out: &mut [u8]) -> Result<()> {
        let about = || self.about(element);
        let own_tag = part.name.map_or("Item".into(), |name| tag(name, &no_words));
        let given_tag = element.tag_name().name();
        if !part.name.map_or(given_tag == "Item", |name| is_name(given_tag, name)) {
            unlike!("{}: the file has <{own_tag}> here", about());
        }

        let inside = self.inside(element);
        let (class, count, parts) = match &part.what {
            What::Record { class, parts, .. } => (Some(*class), None, parts.len()),
            What::List { items, .. } => (None, Some(items.len()), items.len()),
            What::Value(_) | What::Nothing => (None, None, 0),
        };
        match (element.attribute("type"), class) {
            (None, None) => {}
            (Some(given), Some(class)) if is_name(given, class) => {}
            (given, class) => unlike!("{}: its type is {}, and in the file {}", about(), given.unwrap_or("not given"), class.map_or("it has none".into(), |class| tag(class, &no_words))),
        }
        if element.has_attribute("null") != matches!(part.what, What::Nothing) {
            unlike!("{}: a link cannot be made or taken away", about());
        }
        if inside.len() != parts {
            unlike!("{} has {} elements, and the file has {parts}", about(), inside.len());
        }
        let shortened = element.children().any(|child| self.gone.contains(&child.id()));
        let given_count = element.attribute("n").map(str::to_owned);
        if !shortened && given_count != count.map(|count| count.to_string()) {
            unlike!("{}: n is {}, but it has {} items", about(), given_count.as_deref().unwrap_or("not given"), inside.len());
        }

        if let What::Value(slot) = &part.what {
            let (old, choices) = (layout.slot(slot), layout.list_of(slot.choices));
            let text = element.text().unwrap_or_default().trim();
            // the same text may stand for other bytes: a flag of 2 is true as well
            if slot.shape.show(&old, choices, &no_words) != text {
                let new = slot.shape.read(text, &old, choices).with_context(about)?;
                out[slot.at..slot.at + new.len()].copy_from_slice(&layout.turn(slot.shape, &new));
            }
        }
        self.pairs(part, element).try_for_each(|(part, element)| self.values(layout, part, element, out))
    }
}
