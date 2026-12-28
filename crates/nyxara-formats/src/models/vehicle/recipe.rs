//! The game's data about vehicles. Each vehicle has one or more recipes, which list the parts that it is built of; the first
//! recipe is how it comes. A part can be in the vehicle's own file or in one that all share, and refers to others by name:
//! to its model, to where it is attached, to what it changes about the wheels.

pub use nyxara_formats::pso::Record;
use nyxara_core::error::Result;
use nyxara_formats::pso::Layout;
use std::collections::{HashMap, HashSet};

/// The classes of records, and below the names of their members. Where a name is in quotes, the hash is of that name.
mod class {
    pub const PART: u32 = 0x0CAE_F606;
    pub const SET: u32 = 0xF5E9_D7DF;
    pub const SIZE: u32 = 0x9A17_2293;
    pub const ATTACHMENT: u32 = 0xCFFA_35BD;
    pub const ELEMENT: u32 = 0x77F2_B89E;
    pub const VEHICLE: u32 = 0xE59A_A857;
    /// All that are referred to by name from a part, in the order in which they are looked for.
    pub const NAMED: [u32; 5] = [PART, SET, SIZE, ATTACHMENT, ELEMENT];
}
/// The names of a recipe's parts.
pub const PARTS: u32 = member::PARTS;

mod member {
    /// "name"
    pub const NAME: u32 = 0xE6E1_7F14;

    // of a recipe: the hash of the vehicle's name, "colour", the names of its parts
    pub const VEHICLE: u32 = 0xFB1F_80FF;
    pub const COLOUR: u32 = 0x5BDC_13E3;
    pub const PARTS: u32 = 0xE89B_8540;

    // of a part: "slot", "elements", "features"; of a set of features: "mods"; of an element: "asset"
    pub const SLOT: u32 = 0x37A6_F9EF;
    pub const ELEMENTS: u32 = 0x7E5D_1612;
    pub const FEATURES: u32 = 0x61E1_E572;
    pub const MODS: u32 = 0xBF34_0AAB;
    pub const ASSET: u32 = 0x8605_BF0E;

    // of an attachment: a record with the bone and how it is turned there, "flags", "mirror"
    pub const PLACE: u32 = 0xA8F2_CFB7;
    pub const BONE: u32 = 0xCA4B_A271;
    pub const TURN: u32 = 0xAEC3_4EAC;
    pub const FLAGS: u32 = 0x67D2_6872;
    pub const MIRROR: u32 = 0x5460_3423;

    // of what changes a size: for which wheel alone, "axle", radius of the rim, the rim's share of the tyre, radius of the
    // tyre, "width", whether these are added to what there is
    pub const WHEEL: u32 = 0xBA43_4B0E;
    pub const AXLE: u32 = 0xA12D_16C3;
    pub const RIM: u32 = 0xAF61_C6DA;
    pub const SHARE: u32 = 0x3D37_E0DF;
    pub const TYRE: u32 = 0x50A7_6E0E;
    pub const WIDTH: u32 = 0x96BE_ECA0;
    pub const ADDS: u32 = 0x0341_FF8F;

    /// Of the vehicle: the radius of its rims in front, at the back, and in the middle.
    pub const RIMS: [u32; 3] = [0x9333_01BE, 0x7670_6238, 0x3D6B_297A];
}

/// What `slot` says for the two parts of a wheel: "rims" and "tyres".
const RIMS: u32 = 0x5FBD_8E4D;
const TYRES: u32 = 0x85BE_39BE;
/// Magenta. No vehicle in the game is, so this stands for something that is chosen elsewhere.
const NO_PAINT: [u8; 4] = [0xFF, 0x00, 0xFF, 0xFF];

/// One file of this data.
pub struct Data<'a> {
    layout: Layout<'a>,
    /// The contents of each record with a name, by its class and its name.
    named: HashMap<(u32, u32), &'a [u8]>,
}

/// How a part sits on a wheel's bone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attachment {
    pub bone: u32,
    /// An axis and the angle to turn the part around it.
    pub turn: [f32; 4],
    pub left: bool,
    pub mirror: bool,
}

/// A rim or a tyre.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The hash of its model's name.
    pub model: u64,
    pub attachments: Vec<Attachment>,
}

/// A change to the size of some wheels. All lengths are in metres, and 0 changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    /// Not 0 if it is for a single wheel.
    pub wheel: u32,
    /// 0 is in front, 1 in the middle, 2 at the back, 3 stands for all.
    pub axle: u32,
    pub rim: f32,
    /// The rim's radius as a part of the tyre's.
    pub share: f32,
    pub tyre: f32,
    pub width: f32,
    pub adds: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Recipe {
    pub rim: Option<Part>,
    pub tyre: Option<Part>,
    pub changes: Vec<Change>,
    /// The radius of the vehicle's own rims in front, at the back, and in the middle.
    pub rims: [f32; 3],
}

impl<'a> Data<'a> {
    pub fn read(bytes: &'a [u8], first: usize) -> Result<Data<'a>> {
        let layout = Layout::open(bytes, first)?;
        let mut named = HashMap::new();
        for class in class::NAMED.into_iter().chain(nyxara_formats::models::vehicle::colours::CLASSES) {
            for bytes in layout.records(class) {
                if let Some(name) = (Record { layout: &layout, class, bytes }).get(member::NAME) {
                    named.entry((class, name)).or_insert(bytes);
                }
            }
        }
        Ok(Data { layout, named })
    }

    fn find(&self, name: u32) -> Option<Record<'_, 'a>> {
        class::NAMED.into_iter().find_map(|class| self.of(class, name))
    }

    /// The record of a class with this name.
    pub fn of(&self, class: u32, name: u32) -> Option<Record<'_, 'a>> {
        self.named.get(&(class, name)).map(|bytes| Record { layout: &self.layout, class, bytes })
    }

    /// All records of a class.
    pub fn all(&self, class: u32) -> impl Iterator<Item = Record<'_, 'a>> {
        self.layout.records(class).map(move |bytes| Record { layout: &self.layout, class, bytes })
    }

    /// The first recipe of a vehicle, by the hash of the vehicle's name.
    pub fn first(&self, vehicle: u32) -> Option<Record<'_, 'a>> {
        // the class of the recipes has no known name, but no other has these members
        let classes = self.layout.classes_with(&[member::VEHICLE, member::COLOUR, member::PARTS]);
        classes.flat_map(|class| self.layout.records(class).map(move |bytes| Record { layout: &self.layout, class, bytes })).find(|recipe| recipe.get(member::VEHICLE) == Some(vehicle))
    }

    pub fn paint(&self, vehicle: u32) -> Option<[u8; 4]> {
        self.first(vehicle)?.get(member::COLOUR).filter(|colour| *colour != NO_PAINT)
    }

    /// What the first recipe of a vehicle says about its wheels. This is the vehicle's own file; what is not in it is in
    /// `shared`.
    pub fn recipe(&self, shared: &Data, vehicle: u32) -> Option<Recipe> {
        let first = self.first(vehicle)?;
        let find = |name: u32| self.find(name).or_else(|| shared.find(name));
        let mut recipe = Recipe::default();
        if let Some(bytes) = self.layout.records(class::VEHICLE).next() {
            let own = Record { layout: &self.layout, class: class::VEHICLE, bytes };
            recipe.rims = member::RIMS.map(|member| own.get(member).unwrap_or(0.0));
        }
        // the features of a part come before the next part. In which order the game takes them is not known; it matters
        // for four vehicles only, which have two rims that differ by a centimetre
        let mut open: Vec<u32> = first.names(member::PARTS).rev().collect();
        let mut seen = HashSet::new();
        while let Some(name) = open.pop() {
            if !seen.insert(name) {
                continue;
            }
            let Some(record) = find(name) else { continue };
            match record.class {
                class::PART => {
                    let slot = match record.get(member::SLOT) {
                        Some(RIMS) => Some(&mut recipe.rim),
                        Some(TYRES) => Some(&mut recipe.tyre),
                        _ => None,
                    };
                    if let Some(slot @ None) = slot {
                        *slot = part(&record, find);
                    }
                    open.extend(record.names(member::FEATURES).rev());
                }
                class::SET => open.extend(record.names(member::MODS).rev()),
                class::SIZE => recipe.changes.extend(change(&record)),
                _ => {}
            }
        }
        Some(recipe)
    }
}

fn part<'l, 'a: 'l>(record: &Record<'l, 'a>, find: impl Fn(u32) -> Option<Record<'l, 'a>>) -> Option<Part> {
    let of = |class: u32| move |record: &Record| record.class == class;
    let element = record.names(member::ELEMENTS).next().and_then(&find).filter(of(class::ELEMENT))?;
    let attachment = |record: Record| {
        let place = record.inner(member::PLACE)?;
        Some(Attachment {
            bone: place.get(member::BONE)?,
            turn: place.get(member::TURN)?,
            left: record.get::<u8>(member::FLAGS)? & 1 == 1,
            mirror: record.get::<u8>(member::MIRROR)? != 0,
        })
    };
    let attachments = record.names(member::FEATURES).filter_map(&find).filter(of(class::ATTACHMENT)).filter_map(attachment).collect();
    Some(Part { model: element.get(member::ASSET)?, attachments })
}

fn change(record: &Record) -> Option<Change> {
    Some(Change {
        wheel: record.get(member::WHEEL)?,
        axle: record.get(member::AXLE)?,
        rim: record.get(member::RIM)?,
        share: record.get(member::SHARE)?,
        tyre: record.get(member::TYRE)?,
        width: record.get(member::WIDTH)?,
        adds: record.get::<u8>(member::ADDS)? != 0,
    })
}

#[cfg(test)]
mod tests;
