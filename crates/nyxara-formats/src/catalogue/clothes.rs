//! All that a character's kit says: every item with every state it can be in, and every outfit. `models/wardrobe.rs` reads of it
//! what is needed to dress someone; here nothing is left out.
//!
//! An item can be made from another one, which may be in the kits' shared file, and has from it what it does not say itself.
//! What it says freely are tags: a key with a list of values.

use nyxara_core::error::{Context, Result};
use nyxara_formats::catalogue::name;
use nyxara_formats::pso::{Layout, Record, Words};
use roxmltree::Node;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

const ITEM: u32 = 0xF795_E8BA;
const STATE: u32 = 0x37E5_2277;
const OUTFIT: u32 = 0xA9D5_7751;

mod member {
    pub const ID: u32 = 0x6512_1749;
    pub const PARENT: u32 = 0x080E_EC39;
    /// "Category"
    pub const CATEGORY: u32 = 0xB536_67BE;
    pub const STATES: u32 = 0xEBAC_F18C;
    pub const TAGS: u32 = 0x12F8_5293;
    /// The surfaces and colours of what the item is made of.
    pub const PRESET: u32 = 0xE13E_BAF8;
    pub const PALETTE: u32 = 0x5ECF_9331;
    pub const ROWS: [u32; 3] = [0xC4D7_5D79, 0xF4FB_3DEC, 0xAB5D_2A85];
    // of a state: "StateName", its model with the base colour behind it, its layer, what it hides, and what from further away
    pub const STATE: u32 = 0x3EAD_DCD7;
    pub const MAPS: u32 = 0xE7CB_9E1B;
    pub const LAYER: u32 = 0x1D52_BC91;
    pub const HIDES: u32 = 0x35FF_19D7;
    pub const HIDES_FAR: u32 = 0x3B76_01DE;
    pub const COLOUR: u32 = 0x46D2_6D93;
    pub const STATE_TAGS: u32 = 0x20E0_F6ED;
    // of an outfit: its items
    pub const WORN: u32 = 0xFB5B_B20D;
    /// "Key" and "Item" of a pair.
    pub const KEY: u32 = 0x6098_A50E;
    pub const VALUE: u32 = 0x063F_A3F2;
}

/// What the tags are about, as far as it is known.
const TAGS: [(u32, &str); 14] = [
    (0x4BFD_27DD, "head"), (0x023E_5A2F, "painted_hair"), (0x2A8C_DB1D, "garment"), (0xA947_3AB4, "style"), (0xE606_17AE, "colour"), (0xFE33_0559, "length"),
    (0xF7B1_4EB8, "hair_colour"), (0x3938_F375, "hair_colour_instead"), (0x2CD3_1B46, "strand_colours"), (0xB28C_2B3F, "strand_colour_by_category"),
    (0x7B0E_292D, "hair_family"), (0xD9F1_087B, "decorations"), (0x179C_8D5C, "rig_presets"), (0x46E1_A048, "shaping_asset"),
];

/// The most items in a line; more would be a circle.
const LONGEST: usize = 16;

type Tags = BTreeMap<u32, Vec<u32>>;

/// What an item says itself.
#[derive(Clone, Default)]
struct Own {
    parent: u32,
    category: u32,
    preset: u32,
    palette: u32,
    rows: [u8; 3],
    tags: Tags,
    states: usize,
}

/// The items of the file that all kits share.
#[derive(Default)]
pub struct Shared(HashMap<u32, Own>);

fn tags(record: &Record, member: u32) -> Tags {
    record.pairs(member).iter().filter_map(|pair| Some((pair.get(member::KEY)?, pair.names(member::VALUE).collect()))).collect()
}

fn tags_json(tags: &Tags, words: Words) -> Value {
    let called = |key: u32| TAGS.iter().find(|tag| tag.0 == key).map_or_else(|| nyxara_formats::pso::named(key, words), |tag| tag.1.to_string());
    tags.iter().map(|(key, values)| (called(*key), nyxara_formats::catalogue::names(values, words))).collect::<Map<_, _>>().into()
}

/// The numbers of the regions in a set of 256 bits, from 1.
fn regions(set: &[u8]) -> Vec<usize> {
    (0..8 * set.len()).filter(|bit| set[bit / 8] >> (bit % 8) & 1 == 1).map(|bit| bit + 1).collect()
}

/// For each layer the regions that are not seen.
fn hidden(pairs: &[Record], words: Words) -> Vec<Value> {
    pairs.iter().filter_map(|pair| {
        let set: [u8; 32] = pair.get(member::VALUE)?;
        Some(json!({ "layer": name(pair.get(member::KEY)?, words), "regions": regions(&set) }))
    }).collect()
}

fn own(item: &Record) -> Own {
    Own {
        parent: item.get(member::PARENT).unwrap_or(0),
        category: item.get(member::CATEGORY).unwrap_or(0),
        preset: item.get(member::PRESET).unwrap_or(0),
        palette: item.get(member::PALETTE).unwrap_or(0),
        rows: member::ROWS.map(|row| item.get(row).unwrap_or(255)),
        tags: tags(item, member::TAGS),
        states: item.list(member::STATES).len(),
    }
}

fn items(layout: &Layout) -> HashMap<u32, Own> {
    layout.all(ITEM).filter_map(|item| Some((item.get(member::ID)?, own(&item)))).collect()
}

impl Shared {
    pub fn read(contents: &[u8], first: usize) -> Result<Shared> {
        Ok(Shared(items(&Layout::any(contents, first)?)))
    }
}

fn state(record: &Record, words: Words, models: &dyn Fn(u64) -> Option<String>) -> Value {
    let texture = |hash: u64| if hash == 0 { Value::Null } else { models(hash).unwrap_or_else(|| format!("{hash:016x}")).into() };
    let maps = record.get::<[u8; 16]>(member::MAPS).or_else(|| record.inner(member::MAPS).and_then(|maps| maps.bytes.first_chunk().copied())).unwrap_or([0; 16]);
    let [model, colour] = [0, 8].map(|at| u64::from_le_bytes(maps[at..at + 8].try_into().unwrap()));
    let far: Vec<Value> = record.pairs(member::HIDES_FAR).iter().filter_map(|pair| {
        let by_distance: Vec<Value> = pair.pairs(member::VALUE).iter().filter_map(|far| {
            let set: [u8; 32] = far.get(member::VALUE)?;
            Some(json!({ "from_level": far.get::<u8>(member::KEY)?, "regions": regions(&set) }))
        }).collect();
        (!by_distance.is_empty()).then(|| json!({ "layer": name(pair.get(member::KEY).unwrap_or(0), words), "hides": by_distance }))
    }).collect();
    json!({
        "state": name(record.get(member::STATE).unwrap_or(0), words), "model": texture(model), "base_colour": texture(colour),
        "colour": record.get::<u32>(member::COLOUR).filter(|colour| *colour != 0).map(|colour| format!("#{colour:08X}")),
        "layer": name(record.get(member::LAYER).unwrap_or(0), words),
        "hides": hidden(&record.pairs(member::HIDES), words), "hides_far": far, "tags": tags_json(&tags(record, member::STATE_TAGS), words),
        // all of it once more as it is, so that nothing is lost
        "all": record.json(words).unwrap_or(Value::Null),
    })
}

/// A kit: its items with what each has from those it is made from, and its outfits.
pub fn kit(contents: &[u8], first: usize, shared: &Shared, words: Words, models: &dyn Fn(u64) -> Option<String>) -> Result<Value> {
    let layout = Layout::any(contents, first)?;
    layout.size(ITEM).context("this is no kit of clothes")?;
    let known = items(&layout);
    let find = |id: u32| known.get(&id).or_else(|| shared.0.get(&id)).map(|item| (id, item));
    let line = |id: u32| std::iter::successors(find(id), move |(own, item)| find(item.parent).filter(|(parent, _)| parent != own)).take(LONGEST);
    let hex = |id: u32| format!("{id:08x}");

    let items: Vec<Value> = layout.all(ITEM).filter_map(|record| {
        let id: u32 = record.get(member::ID)?;
        let first_of = |of: fn(&Own) -> u32| line(id).map(|(_, item)| of(item)).find(|hash| *hash != 0).unwrap_or(0);
        let mut all_tags = Tags::new();
        for (_, item) in line(id) {
            for (key, values) in &item.tags { all_tags.entry(*key).or_insert_with(|| values.clone()); }
        }
        // the item that names a palette has its rows, too
        let painted = line(id).find(|(_, item)| item.rows.iter().any(|row| *row != 255) || item.palette != 0).map(|(from, item)| json!({
            "palette": name(item.palette, words), "rows": item.rows.map(|row| (row != 255).then_some(row)), "from": hex(from),
        }));
        let states = record.list(member::STATES);
        // one without states of its own has those of the next that has some
        let from = line(id).find(|(_, item)| item.states > 0).map(|(from, _)| hex(from));
        Some(json!({
            "id": hex(id), "made_from": line(id).skip(1).map(|(id, _)| hex(id)).collect::<Vec<_>>(), "category": name(first_of(|item| item.category), words),
            "preset": name(first_of(|item| item.preset), words), "tint": painted, "tags": tags_json(&all_tags, words),
            "states": states.iter().filter(|state| state.class == STATE).map(|one| state(one, words, models)).collect::<Vec<_>>(), "states_from": from,
        }))
    }).collect();

    let outfits: Vec<Value> = layout.all(OUTFIT).filter_map(|outfit| {
        // it can name other outfits, too: a head, a body
        let (items, others): (Vec<Record>, Vec<Record>) = outfit.list(member::WORN).into_iter().partition(|worn| worn.get(member::ID).is_some_and(|id| find(id).is_some()));
        let id = |worn: &Record| hex(worn.get(member::ID).unwrap_or(0));
        Some(json!({
            "id": hex(outfit.get(member::ID)?),
            "items": items.iter().map(|worn| json!({ "item": id(worn), "state": name(worn.get(member::STATE).unwrap_or(0), words) })).collect::<Vec<_>>(),
            "with": others.iter().map(id).collect::<Vec<_>>(),
            "all": outfit.json(words).ok()?,
        }))
    }).collect();
    Ok(json!({ "items": items, "outfits": outfits }))
}

/// An element as JSON: one with only a `value` or a text is that, a list of `<Item>`s is a list.
fn element(node: Node) -> Value {
    let plain = |text: &str| match text.trim() {
        "true" => true.into(),
        "false" => false.into(),
        text => text.parse::<f64>().ok().filter(|number| number.is_finite()).map_or_else(|| text.into(), Value::from),
    };
    let children: Vec<Node> = node.children().filter(Node::is_element).collect();
    if children.is_empty() {
        let attributes: Vec<_> = node.attributes().collect();
        return match &attributes[..] {
            [] => plain(node.text().unwrap_or_default()),
            [one] if one.name() == "value" => plain(one.value()),
            all => all.iter().filter(|one| one.name() != "key").map(|one| (one.name().to_string(), plain(one.value()))).collect::<Map<_, _>>().into(),
        };
    }
    if children.iter().all(|child| child.has_tag_name("Item")) {
        return children.into_iter().map(element).collect();
    }
    children.into_iter().map(|child| (child.tag_name().name().to_string(), element(child))).collect::<Map<_, _>>().into()
}

/// How dirt and blood look on clothes and skin: the presets of the game's graphics definitions, which are XML, each with its
/// colour and its masks in place of their names. None if the file has none.
pub fn dirt(xml: &str) -> Option<Value> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let section = |called: &str| -> Map<String, Value> {
        let section = document.descendants().find(|node| node.has_tag_name(called));
        section.into_iter().flat_map(|section| section.children()).filter_map(|item| Some((item.attribute("key")?.to_string(), element(item)))).collect()
    };
    let (mut dirt, colours, masks) = (section("DirtDefinitions"), section("CannedColors"), section("AlphaChannels"));
    for preset in dirt.values_mut() {
        for (called, list) in [("ColorLookup", &colours), ("AlphaMasksLookup", &masks)] {
            if let Some(found) = preset[called].as_str().and_then(|name| list.get(name)).cloned() { preset[called] = found; }
        }
    }
    (!dirt.is_empty()).then(|| dirt.into())
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::joaat;
    use nyxara_formats::catalogue::clothes::*;
    use nyxara_formats::pso::making::{item, Making, Put, Put::*};

    fn list(block: u32, count: u16) -> [Put; 4] {
        [Link(block, 0), Short(count), Short(count), Word(0)]
    }

    fn sample() -> Vec<u8> {
        let (tag, hide, worn) = (0x71, 0x72, 0x73);
        let one = |id: u32, parent: u32, preset: u32, states: (u32, u16), tags: (u32, u16)| {
            let mut all = vec![Word(id), Word(parent), Word(joaat("hats")), Word(preset)];
            all.extend(list(states.0, states.1));
            all.extend([Raw(vec![0; 8]), Link(tags.0, 0), Short(tags.1), Short(tags.1), Word(0)]);
            all
        };
        let mut items = one(1, 2, 0, (0, 0), (2, 1));
        items.extend(one(2, 1, joaat("wool"), (3, 1), (4, 2)));
        let mut tags = [Word(0xE606_17AE), Word(0)].to_vec();
        tags.extend(list(5, 1));
        let mut more = [Word(0xE606_17AE), Word(0)].to_vec();
        more.extend(list(6, 1));
        more.extend([Word(0xA947_3AB4), Word(0)]);
        more.extend(list(6, 1));
        let mut state = vec![Word(joaat("base")), Word(joaat("top")), Raw([0x66u64.to_le_bytes(), 0x77u64.to_le_bytes()].concat())];
        state.extend([Raw(vec![0; 8]), Link(7, 0), Short(1), Short(1), Word(0)]);
        let mut set = vec![0; 32];
        (set[0], set[31]) = (0b101, 0x80);
        let mut outfit = vec![Word(9), Word(0)];
        outfit.extend(list(9, 2));
        Making::default()
            .class(ITEM, 56, &[(member::ID, 0, 21, 0, 0), (member::PARENT, 4, 21, 0, 0), (member::CATEGORY, 8, 21, 0, 0), (member::PRESET, 12, 21, 0, 0), (member::STATES, 16, 82, 6, 0), (member::TAGS, 32, 113, 0, 0), item(5, STATE)])
            .class(tag, 24, &[(member::KEY, 0, 21, 0, 0), (member::VALUE, 8, 82, 2, 0), item(21, 0)])
            .class(STATE, 48, &[(member::STATE, 0, 21, 0, 0), (member::LAYER, 4, 21, 0, 0), (member::MAPS, 8, 23, 0, 0), (member::HIDES, 24, 113, 0, 0)])
            .class(hide, 36, &[(member::KEY, 0, 21, 0, 0), (member::VALUE, 4, 54, 0, 0)])
            .class(OUTFIT, 24, &[(member::ID, 0, 21, 0, 0), (member::WORN, 8, 82, 2, 0), item(5, worn)])
            .class(worn, 8, &[(member::ID, 0, 21, 0, 0), (member::STATE, 4, 21, 0, 0)])
            .block(ITEM, &items)
            .block(tag, &tags)
            .block(STATE, &state)
            .block(tag, &more)
            .block(21, &[Word(joaat("red"))])
            .block(21, &[Word(joaat("blue"))])
            .block(hide, &[Word(joaat("under")), Raw(set)])
            .block(OUTFIT, &outfit)
            .block(worn, &[Word(1), Word(joaat("base")), Word(77), Word(0)])
            .file(1)
    }

    #[test]
    fn items_have_what_their_parents_say() {
        let words = |hash: u32| ["hats", "wool", "base", "top", "red", "blue", "under"].into_iter().find(|word| joaat(word) == hash).map(String::from);
        let made = kit(&sample(), 0, &Shared::default(), &words, &|hash| (hash == 0x66).then(|| "hat_01".into())).unwrap();
        let hat = &made["items"][0];
        // the two are made from each other, which must end
        assert_eq!(hat["made_from"].as_array().unwrap().len(), LONGEST - 1);
        assert_eq!((&hat["category"], &hat["preset"], &hat["states_from"]), (&json!("hats"), &json!("wool"), &json!("00000002")));
        assert_eq!(hat["tags"], json!({ "style": ["blue"], "colour": ["red"] }));
        let state = &made["items"][1]["states"][0];
        assert_eq!((&state["model"], &state["base_colour"], &state["layer"]), (&json!("hat_01"), &json!("0000000000000077"), &json!("top")));
        assert_eq!(state["hides"], json!([{ "layer": "under", "regions": [1, 3, 256] }]));
        assert_eq!((&made["outfits"][0]["items"], &made["outfits"][0]["with"]), (&json!([{ "item": "00000001", "state": "base" }]), &json!(["0000004d"])));
    }

    #[test]
    fn dirt_has_its_colours() {
        let xml = r#"<Graphics>
            <CannedColors><Item key="mud" w="1" x="90" y="70" z="50" /></CannedColors>
            <AlphaChannels><Item key="splash"><Item><Probability value="0.5" /><Channel value="2" /></Item></Item></AlphaChannels>
            <DirtDefinitions><Item key="Muddy"><Amount value="0.25" /><ClothDirtModifiers><Rough value="1" /></ClothDirtModifiers><ColorLookup>mud</ColorLookup><AlphaMasksLookup>splash</AlphaMasksLookup></Item></DirtDefinitions>
        </Graphics>"#;
        let right = json!({ "Muddy": {
            "Amount": 0.25, "ClothDirtModifiers": { "Rough": 1.0 }, "ColorLookup": { "w": 1.0, "x": 90.0, "y": 70.0, "z": 50.0 }, "AlphaMasksLookup": [{ "Probability": 0.5, "Channel": 2.0 }],
        } });
        assert_eq!((dirt(xml), dirt("<a/>"), dirt("no xml")), (Some(right), None, None));
    }
}
