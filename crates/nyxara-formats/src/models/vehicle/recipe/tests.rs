use nyxara_core::hash::joaat;
use nyxara_formats::models::vehicle::recipe::*;
use nyxara_formats::pso::making::{item, Making, Put::{self, *}};

const RECIPE: u32 = 0xAAAA_0001;
const PLACE: u32 = 0xAAAA_0002;
const NAMES: u32 = 0xAAAA_0003;

/// The classes as in the game's files, with other places for the members.
fn classes() -> Making {
    let word = |name: u32, at: u32| (name, at, 21, 0, 0);
    let float = |name: u32, at: u32| (name, at, 33, 0, 0);
    let byte = |name: u32, at: u32| (name, at, 17, 0, 0);
    let list = |name: u32, at: u32, number: u16| (name, at, 92, number, 0);
    Making::default()
        .class(RECIPE, 0x20, &[word(member::VEHICLE, 4), word(member::COLOUR, 8), list(member::PARTS, 0x10, 3), item(21, 0)])
        .class(class::VEHICLE, 0x10, &[float(member::RIMS[0], 0), float(member::RIMS[1], 4), float(member::RIMS[2], 8)])
        .class(class::PART, 0x30, &[word(member::NAME, 0), word(member::SLOT, 4), list(member::ELEMENTS, 0x10, 4), list(member::FEATURES, 0x20, 4), item(21, 0)])
        .class(class::SET, 0x20, &[word(member::NAME, 0), list(member::MODS, 0x10, 2), item(21, 0)])
        .class(class::ELEMENT, 0x10, &[word(member::NAME, 0), (member::ASSET, 8, 18, 0, 0)])
        .class(class::ATTACHMENT, 0x30, &[word(member::NAME, 0), (member::PLACE, 0x10, 5, 0, PLACE), byte(member::FLAGS, 4), byte(member::MIRROR, 5)])
        .class(PLACE, 0x20, &[(member::TURN, 0, 50, 0, 0), word(member::BONE, 0x10)])
        .class(class::SIZE, 0x20, &[
            word(member::NAME, 0), word(member::WHEEL, 4), word(member::AXLE, 8), float(member::RIM, 12), float(member::SHARE, 16), float(member::TYRE, 20),
            float(member::WIDTH, 24), byte(member::ADDS, 28),
        ])
}

/// Lists of names go to block 1.
#[derive(Default)]
struct Lists(Vec<Put>);

impl Lists {
    fn add(&mut self, names: &[u32]) -> [Put; 3] {
        let at = 4 * self.0.len() as u32;
        self.0.extend(names.iter().map(|name| Word(*name)));
        [Word(names.len() as u32), Word(names.len() as u32), if names.is_empty() { Link(0, 0) } else { Link(1, at) }]
    }

    fn recipe(&mut self, vehicle: u32, colour: [u8; 4], parts: &[u32]) -> Vec<Put> {
        [vec![Word(0), Word(vehicle), Word(u32::from_le_bytes(colour)), Word(0)], self.add(parts).to_vec()].concat()
    }

    fn part(&mut self, name: u32, slot: u32, elements: &[u32], features: &[u32]) -> Vec<Put> {
        [vec![Word(name), Word(slot), Word(0), Word(0)], self.add(elements).to_vec(), self.add(features).to_vec()].concat()
    }
}

fn attachment(name: u32, it: Attachment) -> Vec<Put> {
    let turn = it.turn.map(Float).to_vec();
    [vec![Word(name), Byte(it.left as u8), Byte(it.mirror as u8), Short(0), Word(0), Word(0)], turn, vec![Word(it.bone), Word(0), Word(0), Word(0)]].concat()
}

fn change(name: u32, it: Change) -> Vec<Put> {
    vec![Word(name), Word(it.wheel), Word(it.axle), Float(it.rim), Float(it.share), Float(it.tyre), Float(it.width), Byte(it.adds as u8), Byte(0), Short(0)]
}

/// A file with the lists and then these blocks.
fn file(lists: Lists, blocks: Vec<(u32, Vec<Vec<Put>>)>) -> (Vec<u8>, usize) {
    let mut making = classes().block(NAMES, &lists.0);
    for (class, records) in blocks {
        making = making.block(class, &records.concat());
    }
    // the last block goes to the second part of the file
    let (bytes, first) = making.block(NAMES, &[Word(0)]).resource(1);
    (bytes, first as usize)
}

#[test]
fn a_recipe_and_its_parts() {
    let car = joaat("car");
    let green = [0x10, 0x80, 0x20, 0xFF];
    let attached = |bone: u32, x: f32, angle: f32, left: bool, mirror: bool| Attachment { bone, turn: [x, 0.0, 1.0 - x, angle], left, mirror };
    let (left, right) = (attached(1, 0.0, 0.0, true, false), attached(2, 1.0, 3.0, false, false));
    let tyre = attached(2, 0.0, 3.0, false, true);
    let share = Change { axle: 3, share: 0.7, ..Default::default() };
    let wider = Change { axle: 2, width: 0.06, adds: true, ..Default::default() };
    let larger = Change { axle: 3, tyre: 0.0125, adds: true, ..Default::default() };

    let mut lists = Lists::default();
    let recipes = vec![
        lists.recipe(7, NO_PAINT, &[40]),
        // 99 is nowhere, the second rim is not taken, and nothing counts twice
        lists.recipe(car, green, &[10, 99, 20, 30, 11, 10]),
        lists.recipe(car, NO_PAINT, &[40]),
    ];
    let own = file(lists, vec![(RECIPE, recipes), (class::VEHICLE, vec![vec![Float(0.26), Float(0.25), Float(-1.0), Word(0)]]), (class::SIZE, vec![change(41, larger)])]);

    let mut lists = Lists::default();
    let parts = vec![lists.part(10, RIMS, &[50], &[60, 61, 42]), lists.part(20, TYRES, &[51], &[62]), lists.part(11, RIMS, &[51], &[43]), lists.part(40, 5, &[], &[])];
    let set = [vec![Word(30), Word(0), Word(0), Word(0)], lists.add(&[41, 98]).to_vec()].concat();
    let element = |name: u32, asset: u64| vec![Word(name), Word(0), Raw(asset.to_le_bytes().to_vec())];
    let shared = file(lists, vec![
        (class::PART, parts),
        (class::SET, vec![set]),
        // the vehicle's own 41 comes before this one
        (class::SIZE, vec![change(41, Change { tyre: 0.5, ..larger }), change(42, share), change(43, wider)]),
        (class::ATTACHMENT, vec![attachment(60, left), attachment(61, right), attachment(62, tyre)]),
        (class::ELEMENT, vec![element(50, 0x1111), element(51, 0x2222)]),
    ]);
    let (own, shared) = (Data::read(&own.0, own.1).unwrap(), Data::read(&shared.0, shared.1).unwrap());
    let recipe = own.recipe(&shared, car).unwrap();
    assert_eq!(recipe, Recipe {
        rim: Some(Part { model: 0x1111, attachments: vec![left, right] }),
        tyre: Some(Part { model: 0x2222, attachments: vec![tyre] }),
        changes: vec![share, larger, wider],
        rims: [0.26, 0.25, -1.0],
    });
    assert_eq!(own.recipe(&shared, 7), Some(Recipe { rims: [0.26, 0.25, -1.0], ..Default::default() }));
    assert!(own.recipe(&shared, 8).is_none() && shared.recipe(&shared, car).is_none());
    // only the first recipe counts, and magenta is no paint
    assert_eq!([own.paint(car), own.paint(7), own.paint(8)], [Some(green), None, None]);
    assert!(Data::read(&[0; 0x60], 0x60).is_err());
}
