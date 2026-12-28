//! A record of a class that is known, for reading some of its members without going through the whole file.

use nyxara_core::resource::{value, values, Value};
use nyxara_formats::metadata::pso::Layout;

#[derive(Clone, Copy)]
pub struct Record<'l, 'a> {
    pub layout: &'l Layout<'a>,
    pub class: u32,
    pub bytes: &'a [u8],
}

impl<'l, 'a> Record<'l, 'a> {
    pub fn get<T: Value>(&self, member: u32) -> Option<T> {
        value(self.bytes, self.layout.place(self.class, member)?)
    }

    /// A list of names.
    pub fn names(&self, member: u32) -> impl DoubleEndedIterator<Item = u32> + use<'a> {
        let list = self.layout.place(self.class, member).map_or(&[][..], |place| self.layout.list(self.bytes, place, 4));
        values::<u32>(list).collect::<Vec<_>>().into_iter()
    }

    /// A list of small numbers.
    pub fn bytes(&self, member: u32) -> Vec<u8> {
        self.layout.place(self.class, member).map_or(&[][..], |place| self.layout.list(self.bytes, place, 1)).to_vec()
    }

    /// A list of records.
    pub fn list(&self, member: u32) -> Vec<Self> {
        self.layout.items(self.class, self.bytes, member).into_iter().map(|(class, bytes)| Record { layout: self.layout, class, bytes }).collect()
    }

    pub fn inner(&self, member: u32) -> Option<Self> {
        let (class, bytes) = self.layout.inner(self.class, self.bytes, member)?;
        Some(Record { layout: self.layout, class, bytes })
    }

    /// The record that a member leads to.
    pub fn linked(&self, member: u32) -> Option<Self> {
        let (class, bytes) = self.layout.resolve(self.get(member)?)?;
        Some(Record { layout: self.layout, class, bytes })
    }

    /// The pairs of a map: each a record that has the key and the value.
    pub fn pairs(&self, member: u32) -> Vec<Self> {
        let find = || {
            let (class, width, pairs) = self.layout.map(self.bytes, self.layout.place(self.class, member)?)?;
            Some(pairs.chunks_exact(width).map(|bytes| Record { layout: self.layout, class, bytes }).collect())
        };
        find().unwrap_or_default()
    }

    /// Whether the class has this member.
    pub fn has(&self, member: u32) -> bool {
        self.layout.place(self.class, member).is_some()
    }
}

impl<'a> Layout<'a> {
    /// The same as `records`, each with its class.
    pub fn all(&self, class: u32) -> impl Iterator<Item = Record<'_, 'a>> {
        self.records(class).map(move |bytes| Record { layout: self, class, bytes })
    }

    /// Every record of every class that has these members.
    pub fn all_with<'l>(&'l self, members: &'l [u32]) -> impl Iterator<Item = Record<'l, 'a>> + 'l {
        self.classes_with(members).flat_map(|class| self.all(class))
    }
}
