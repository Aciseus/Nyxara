//! Who and what is in a cutscene, and when its cameras change: from the scene's file (`.zas`), which is game data (`pso.rs`).
//!
//! A scene has a table of all that plays in it. Its keys are the hashes of the names that the scene's clips have (`lucia`,
//! `rs_camera_8`); a person has the 64-bit number of a character there, a thing that of a model. The table has groups of
//! sixteen places, and before them a byte for each, whose highest bit says that nothing is there.
//!
//! What happens in a scene are events in lists. An event can have a list of its own, whose times count from its start.

use nyxara_core::error::Result;
use nyxara_core::resource::{value, Value};
use nyxara_formats::pso::Layout;

mod class {
    pub const PERSON: u32 = 0x64D9_7283;
    pub const THING: u32 = 0x1C06_68F2;
    pub const CAMERA: u32 = 0x5287_C842;
    /// A camera is shown from here on, and a camera moves.
    pub const CUT: u32 = 0x275C_0161;
    pub const CAMERA_CLIP: u32 = 0x4591_B45B;
    pub const EVENTS: u32 = 0xEED7_E46F;
}

mod member {
    /// Of a group of a table: the bytes, and the pairs with "Key" and "Item".
    pub const TAKEN: u32 = 0xB879_4C89;
    pub const PAIRS: u32 = 0x93C4_95AF;
    pub const KEY: u32 = 0x6098_A50E;
    pub const ITEM: u32 = 0x063F_A3F2;

    pub const CHARACTER: u32 = 0x8A94_4233;
    /// Of a thing: what says its model, and there "modelName".
    pub const SHAPE: u32 = 0xFBFA_718F;
    pub const MODEL: u32 = 0x0B93_9623;

    /// Of the scene: where it is, and there the matrix.
    pub const ORIGIN: u32 = 0xA176_F880;
    pub const MATRIX: u32 = 0x31E3_AD46;

    /// Of an event: "startTime", "endTime", whom it is about, and there the key.
    pub const START: u32 = 0x929D_B78D;
    pub const END: u32 = 0x2B30_C60B;
    pub const WHO: u32 = 0x3950_39A9;
    pub const WHO_KEY: u32 = 0xC3C9_224B;
    pub const EVENTS: u32 = 0xDB01_2F3B;
    pub const OWN_EVENTS: u32 = 0x8809_5688;
}

#[derive(Debug, Default, PartialEq)]
pub struct Staging {
    /// The rows of the matrix that says where in the world the scene is; the last one is the place.
    pub origin: Option<[f32; 16]>,
    /// Keys and characters.
    pub people: Vec<(u32, u64)>,
    /// Keys and models.
    pub things: Vec<(u32, u64)>,
    pub cameras: Vec<u32>,
    /// From when to when which camera is shown, for each stretch of the scene. Every stretch has its own clock.
    pub cuts: Vec<Vec<(f32, f32, u32)>>,
}

/// What is read of an event, with the time its list starts at.
struct Reader<'l, 'a> {
    layout: &'l Layout<'a>,
}

impl<'a> Reader<'_, 'a> {
    fn get<T: Value>(&self, (class, record): (u32, &[u8]), member: u32) -> Option<T> {
        value(record, self.layout.place(class, member)?)
    }

    fn follow(&self, record: (u32, &[u8]), member: u32) -> Option<(u32, &'a [u8])> {
        self.layout.resolve(self.get(record, member)?)
    }

    /// The pairs of all tables of the file.
    fn pairs(&self) -> Vec<(u32, (u32, &'a [u8]))> {
        let mut out = Vec::new();
        for class in self.layout.classes_with(&[member::TAKEN, member::PAIRS]) {
            let Some(taken) = self.layout.place(class, member::TAKEN) else { continue };
            for group in self.layout.records(class) {
                for (number, pair) in self.layout.items(class, group, member::PAIRS).into_iter().enumerate() {
                    if group.get(taken + number).is_some_and(|byte| *byte < 0x80) {
                        out.extend(self.get(pair, member::KEY).zip(self.follow(pair, member::ITEM)));
                    }
                }
            }
        }
        out
    }

    /// The cameras of a list of events, whose times count from `from`.
    fn cuts(&self, list: (u32, &[u8]), from: f32, depth: u8, out: &mut [Vec<(f32, f32, u32)>; 2]) {
        for event in self.layout.items(list.0, list.1, member::EVENTS) {
            let start = from + self.get(event, member::START).filter(|start: &f32| start.is_finite()).unwrap_or(0.0);
            if let Some(sort) = [class::CUT, class::CAMERA_CLIP].iter().position(|class| *class == event.0) {
                let who = self.layout.inner(event.0, event.1, member::WHO).and_then(|who| self.get::<u32>(who, member::WHO_KEY));
                let end = from + self.get(event, member::END).filter(|end: &f32| end.is_finite()).unwrap_or(0.0);
                out[sort].extend(who.filter(|who| *who != 0).map(|who| (start, end, who)));
            }
            if let Some(own) = self.follow(event, member::OWN_EVENTS).filter(|_| depth < 8) {
                self.cuts((class::EVENTS, own.1), start, depth + 1, out);
            }
        }
    }
}

/// Reads a scene's file, `first` being the length of its first block.
pub fn read(contents: &[u8], first: usize) -> Result<Staging> {
    let layout = Layout::any(contents, first)?;
    let reader = Reader { layout: &layout };
    let mut out = Staging::default();
    let origin = || {
        let root = layout.root()?;
        let origin = layout.inner(root.0, root.1, member::ORIGIN)?;
        reader.get::<[f32; 16]>(origin, member::MATRIX)
    };
    out.origin = origin().filter(|matrix| matrix.iter().all(|number| number.is_finite()));

    let (mut lists, mut inner) = (Vec::new(), Vec::new());
    for (key, item) in reader.pairs() {
        match item.0 {
            class::PERSON => out.people.extend(reader.get(item, member::CHARACTER).filter(|model| *model != 0).map(|model| (key, model))),
            class::THING => {
                let model = reader.follow(item, member::SHAPE).and_then(|shape| reader.get(shape, member::MODEL));
                out.things.extend(model.filter(|model| *model != 0).map(|model| (key, model)));
            }
            class::CAMERA => out.cameras.push(key),
            _ => {}
        }
        inner.push(item);
    }
    inner.extend(layout.root());
    for (class, record) in inner {
        lists.extend(layout.inner(class, record, member::EVENTS).filter(|list| list.0 == class::EVENTS));
    }
    for list in lists {
        let mut cuts = [Vec::new(), Vec::new()];
        reader.cuts(list, 0.0, 0, &mut cuts);
        // the cuts say it best; a stretch that has none still moves its cameras one after the other
        let [cut, moves] = cuts;
        let mut stretch = if cut.is_empty() { moves } else { cut };
        stretch.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        stretch.dedup();
        if !stretch.is_empty() && !out.cuts.contains(&stretch) {
            out.cuts.push(stretch);
        }
    }
    out.people.sort_unstable();
    out.people.dedup();
    out.things.sort_unstable();
    out.things.dedup();
    out.cameras.sort_unstable();
    out.cameras.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::animation::staging::*;
    use nyxara_formats::pso::making::{item, Making, Put::{self, *}};

    const SCENE: u32 = 0xAAAA_0001;
    const GROUP: u32 = 0xAAAA_0002;
    const PAIR: u32 = 0xAAAA_0003;
    const SHAPE: u32 = 0xAAAA_0004;
    const PLACE: u32 = 0xAAAA_0005;
    const WHO: u32 = 0xAAAA_0006;
    const MOST: u32 = 4;

    /// The classes as in the game's files, with other places for the members and four places in a group.
    fn classes() -> Making {
        let event = [(member::START, 0, 33, 0, 0), (member::END, 4, 33, 0, 0), (member::WHO, 8, 5, 0, WHO), (member::OWN_EVENTS, 0x10, 7, 0, 0)];
        Making::default()
            .class(SCENE, 0x50, &[(member::ORIGIN, 0, 5, 0, PLACE), (member::EVENTS, 0x40, 5, 0, class::EVENTS)])
            .class(PLACE, 0x40, &[(member::MATRIX, 0, 65, 0, 0)])
            .class(GROUP, 0x10 + MOST * 0x10, &[(member::TAKEN, 0, 80, 1, MOST), item(16, 0), (member::PAIRS, 0x10, 80, 3, MOST), item(5, PAIR)])
            .class(PAIR, 0x10, &[(member::KEY, 0, 21, 0, 0), (member::ITEM, 8, 7, 0, 0)])
            .class(class::PERSON, 0x10, &[(member::CHARACTER, 0, 18, 0, 0)])
            .class(class::THING, 0x10, &[(member::SHAPE, 0, 7, 0, 0)])
            .class(SHAPE, 0x10, &[(member::MODEL, 0, 18, 0, 0)])
            .class(class::CAMERA, 0x10, &[(member::KEY, 0, 21, 0, 0)])
            .class(class::EVENTS, 0x10, &[(member::EVENTS, 0, 92, 1, 0), item(7, 0)])
            .class(class::CUT, 0x20, &event)
            .class(WHO, 8, &[(member::WHO_KEY, 0, 21, 0, 0)])
    }

    fn cut(from: f32, to: f32, who: u32, own: Put) -> Vec<Put> {
        vec![Float(from), Float(to), Word(who), Word(0), own, Raw(vec![0; 8])]
    }

    #[test]
    fn a_scene_says_who_plays_and_when_the_cameras_change() {
        let long = |number: u64| Raw(number.to_le_bytes().to_vec());
        let matrix: Vec<Put> = (0..16).map(|number| Float(number as f32)).collect();
        let pair = |key: u32, block: u32| [Word(key), Word(0), Link(block, 0)];
        // the third place is free, whatever is in it
        let group = [vec![Raw(vec![1, 2, 0x80, 3]), Raw(vec![0; 12])], [pair(11, 3), pair(12, 4), pair(13, 3), pair(14, 6)].concat()].concat();
        let file = classes()
            .block(SCENE, &[matrix, vec![Word(2), Word(2), Link(7, 0)]].concat())
            .block(GROUP, &group)
            .block(class::PERSON, &[long(0xABCD), long(0)])
            .block(class::THING, &[Link(5, 0), long(0)])
            .block(SHAPE, &[long(0x1234), long(0)])
            .block(class::CAMERA, &[Word(0), Word(0), long(0)])
            .block(class::EVENTS, &[Link(8, 0), Link(8, 0x20)])
            // the second one begins with an event of its own, whose time counts from there
            .block(class::CUT, &[cut(0.0, 2.0, 14, long(0)), cut(2.0, 5.0, 15, Link(9, 0))].concat())
            .block(class::EVENTS, &[Word(1), Word(1), Link(10, 0)])
            .block(class::EVENTS, &[Link(11, 0)])
            .block(class::CUT, &cut(1.0, 1.5, 16, long(0)))
            .block(WHO, &[Word(0), Word(0)]);
        let (contents, first) = file.resource(1);
        let staging = read(&contents, first as usize).unwrap();
        assert_eq!(staging.origin.unwrap()[12..15], [12.0, 13.0, 14.0]);
        assert_eq!((&staging.people[..], &staging.things[..], &staging.cameras[..]), (&[(11, 0xABCD)][..], &[(12, 0x1234)][..], &[14][..]));
        assert_eq!(staging.cuts, [vec![(0.0, 2.0, 14), (2.0, 5.0, 15), (3.0, 3.5, 16)]]);
        assert!(read(&[0; 0x80], 0x80).is_err());
    }
}
