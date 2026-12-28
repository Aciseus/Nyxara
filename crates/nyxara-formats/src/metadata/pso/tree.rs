//! The values of a file as a tree, from the root on: what the XML has as elements.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_formats::metadata::pso::value::Shape;
use nyxara_formats::metadata::pso::{kind, special, Form, Layout, Member, ITEM};

pub struct Part {
    /// The member's name; None for an item of a list.
    pub name: Option<u32>,
    pub what: What,
}

pub enum What {
    Value(Slot),
    /// A link that leads nowhere.
    Nothing,
    Record { class: u32, linked: bool, parts: Vec<Part> },
    List { items: Vec<Part>, array: Option<Array> },
}

/// A plain value's place.
pub struct Slot {
    pub at: usize,
    pub shape: Shape,
    /// The list of its choices, if it is one.
    pub choices: u32,
    /// The member's kind, which says more than the shape if that is `Raw`.
    pub kind: u8,
}

/// Where a list is kept. A list of fixed length has no such: it is part of its record.
#[derive(Clone, Copy)]
pub struct Array {
    /// The place of the link and the number of items.
    pub at: usize,
    pub kind: u8,
    pub link: u64,
    pub count: usize,
    /// The bytes of an item; 0 for an empty list.
    pub width: usize,
    /// The items are links to records.
    pub links: bool,
}

impl Array {
    /// Where the link and the number are from `at`, and how many bytes the number has. As many bytes behind it say how
    /// many items there is room for.
    pub fn head(kind: u8) -> Option<(usize, usize, usize)> {
        match kind {
            kind::LIST => Some((0, 8, 2)),
            kind::LONG_LIST => Some((8, 0, 4)),
            kind::MAP => Some((8, 16, 2)),
            kind::BIG_LIST => Some((0, 8, 4)),
            _ => None,
        }
    }
}

impl Part {
    /// Whether anything in it is kept somewhere else, so that a copy of its bytes would share it.
    pub fn leads_elsewhere(&self) -> bool {
        match &self.what {
            What::Record { linked, parts, .. } => *linked || parts.iter().any(Part::leads_elsewhere),
            What::List { items, array } => array.is_some() && !items.is_empty() || items.iter().any(Part::leads_elsewhere),
            What::Value(_) | What::Nothing => false,
        }
    }
}

impl Layout<'_> {
    /// The tree and the number of the root's block; None if the file has no root.
    pub(super) fn tree(&self) -> Result<Option<(Part, usize)>> {
        self.tree_of(Walk::new(self))
    }

    pub(super) fn tree_of(&self, mut walk: Walk) -> Result<Option<(Part, usize)>> {
        let Some(root) = &self.root else { return Ok(None) };
        let parts = walk.record(root.class, root.at, 0)?;
        Ok(Some((Part { name: Some(root.class), what: What::Record { class: root.class, linked: true, parts } }, root.block)))
    }

    /// The bytes of an item of a list.
    fn width(&self, item: &Member) -> Option<usize> {
        match item.kind {
            kind::RECORD => self.size(item.detail),
            kind::LINK => Some(8),
            kind::LIST | kind::LONG_LIST => Some(16),
            plain => Shape::of(plain).map(Shape::bytes),
        }
    }
}

pub(super) struct Walk<'l, 'a> {
    pub layout: &'l Layout<'a>,
    left: usize,
    /// Also goes through the lists that XML cannot change item by item.
    every: bool,
}

impl<'l, 'a> Walk<'l, 'a> {
    pub fn new(layout: &'l Layout<'a>) -> Self {
        // In a sound file every value has bytes of its own. Lists that share theirs could make a tree of any size.
        Walk { layout, left: 8 * layout.bytes.len() + 1024, every: false }
    }

    pub fn of_every_list(layout: &'l Layout<'a>) -> Self {
        Walk { every: true, ..Walk::new(layout) }
    }

    fn width(&self, item: &Member) -> Option<usize> {
        let more = || match item.kind {
            kind::BIG_LIST => Some(16),
            _ => special(item.kind, item.item),
        };
        self.layout.width(item).or_else(|| if self.every { more() } else { None })
    }

    fn spend(&mut self, amount: usize) -> Result<()> {
        self.left = self.left.checked_sub(amount).context("the lists of this file hold more than the file does")?;
        Ok(())
    }

    pub fn record(&mut self, class: u32, at: usize, depth: usize) -> Result<Vec<Part>> {
        ensure!(depth < 64, "the records are nested too deep");
        let class = self.layout.class(class).context("a record of a class that the schema does not have")?;
        ensure!(at + class.size <= self.layout.bytes.len(), "the file ends in the middle of a record");
        let members = class.members.iter().filter(|member| member.name != ITEM);
        members.map(|member| Ok(Part { name: Some(member.name), what: self.what(member, &class.members, at + member.at, depth + 1)? })).collect()
    }

    fn raw(&mut self, at: usize, bytes: usize) -> Result<What> {
        self.slot(at, Shape::Raw { bytes }, 0, 0)
    }

    fn slot(&mut self, at: usize, shape: Shape, choices: u32, kind: u8) -> Result<What> {
        ensure!(at + shape.bytes() <= self.layout.bytes.len(), "the file ends in the middle of a value");
        self.spend(shape.bytes())?;
        Ok(What::Value(Slot { at, shape, choices, kind }))
    }

    /// What `member` has at `at`, `members` being those of its class.
    fn what(&mut self, member: &Member, members: &[Member], at: usize, depth: usize) -> Result<What> {
        self.spend(1)?;
        let layout = self.layout;
        if let Some(shape) = Shape::of(member.kind) {
            return self.slot(at, shape, member.detail, member.kind);
        }
        match member.kind {
            kind::RECORD if layout.class(member.detail).is_some() => Ok(What::Record { class: member.detail, linked: false, parts: self.record(member.detail, at, depth)? }),
            kind::LINK => match layout.follow(layout.link(at)?)? {
                None => Ok(What::Nothing),
                Some(target) if layout.class(target.class).is_some() => Ok(What::Record { class: target.class, linked: true, parts: self.record(target.class, target.at, depth)? }),
                Some(_) => self.raw(at, 8),
            },
            kind::FIXED | kind::LIST | kind::LONG_LIST | kind::MAP => self.list(member, members, at, depth),
            kind::PARTLY | kind::BIG_LIST if self.every => self.list(member, members, at, depth),
            _ => {
                let room = member.room.min(layout.bytes.len().saturating_sub(at));
                let own = special(member.kind, member.item).filter(|bytes| self.every && *bytes <= room);
                match own {
                    Some(bytes) => self.slot(at, Shape::Raw { bytes }, member.detail, member.kind),
                    None => self.raw(at, room),
                }
            }
        }
    }

    fn list(&mut self, member: &Member, members: &[Member], at: usize, depth: usize) -> Result<What> {
        let layout = self.layout;
        let mut item = members.get(member.item as usize).filter(|item| item.name == ITEM).copied();
        let (count, start, link) = match Array::head(member.kind) {
            None if member.kind == kind::PARTLY => {
                let room = member.detail as usize * item.as_ref().and_then(|item| self.width(item)).unwrap_or(0);
                ((layout.number(at + room, 4)? as usize).min(member.detail as usize), Some(at), None)
            }
            None => (member.detail as usize, Some(at), None),
            Some((link, number, width)) => {
                let link = layout.link(at + link)?;
                let target = layout.follow(link)?;
                if member.kind == kind::MAP {
                    // what its pairs are, only the block says
                    item = target.as_ref().map(|target| Member { name: ITEM, at: 0, kind: kind::RECORD, item: 0, detail: target.class, room: 0 });
                }
                (layout.number(at + number, width)? as usize, target.map(|target| target.at), Some(link))
            }
        };
        let width = item.as_ref().and_then(|item| self.width(item));
        let array = link.map(|link| Array { at, kind: member.kind, link, count, width: width.unwrap_or(0), links: item.is_some_and(|item| item.kind == kind::LINK) });
        if count == 0 {
            return Ok(What::List { items: Vec::new(), array });
        }
        let (Some(mut item), Some(width), Some(start)) = (item, width, start) else {
            // of a sort that cannot be shown
            return self.raw(at, if matches!(member.kind, kind::FIXED | kind::MAP) { member.room } else { 16 });
        };
        item.room = width;
        ensure!(start + count * width <= layout.bytes.len(), "the file ends in the middle of a list");
        let items = (0..count).map(|number| Ok(Part { name: None, what: self.what(&item, members, start + number * width, depth + 1)? })).collect::<Result<_>>()?;
        Ok(What::List { items, array })
    }
}

impl Layout<'_> {
    /// The bytes of a value, the lowest byte of each number first.
    pub(super) fn slot(&self, slot: &Slot) -> Vec<u8> {
        self.turn(slot.shape, &self.bytes[slot.at..slot.at + slot.shape.bytes()])
    }

    /// The bytes of a value from the order of this file to the usual one, or back.
    pub(super) fn turn(&self, shape: Shape, bytes: &[u8]) -> Vec<u8> {
        let mut bytes = bytes.to_vec();
        if self.form == Form::Older {
            bytes.chunks_mut(shape.turned()).for_each(<[u8]>::reverse);
        }
        bytes
    }
}
