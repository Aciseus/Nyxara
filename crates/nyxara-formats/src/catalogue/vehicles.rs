//! Everything about each vehicle: what the game knows of its model, how it can be built and painted, which parts can be put on
//! it, what these switch and what they do to its wheels.
//!
//! Most records name the vehicle they are for. Some are filed under the name of its handling instead, or under a name that no
//! vehicle has; `owner` finds out whose they are. Parts name no vehicle, but each vehicle has files of its own for them.

use nyxara_core::error::Result;
use nyxara_core::hash::joaat_exact;
use nyxara_formats::catalogue::{name, names};
use nyxara_formats::pso::{Layout, Record, Words};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

mod class {
    pub const INFO: u32 = 0xE59A_A857;
    /// A way to build a vehicle, and a choice of paints and parts for those on the streets.
    pub const BUILD: u32 = 0x5101_9114;
    pub const VARIETY: u32 = 0xFC1C_7000;
    pub const PART: u32 = 0x0CAE_F606;
    pub const ELEMENT: u32 = 0x77F2_B89E;
    pub const SWITCH: u32 = 0x6191_DDC2;
    /// What a part sets for switches, and what it does to wheels.
    pub const KEY: u32 = 0xB21F_A2E2;
    pub const WHEELS: u32 = 0x9A17_2293;
    pub const TITLE: u32 = 0x3AA9_295B;
    /// Which lights flash and how, and what says that a part has them.
    pub const LIGHTS: u32 = 0x0F93_517E;
    pub const HAS_LIGHTS: u32 = 0xDA59_2D57;
}

mod member {
    pub const NAME: u32 = 0xE6E1_7F14;
    pub const VEHICLE: u32 = 0xFB1F_80FF;
    // of a vehicle: "gameName", "handlingId"
    pub const GAME_NAME: u32 = 0x120E_5836;
    pub const HANDLING: u32 = 0xEC41_BD9C;
    // of a way to build it: "colour", the names of its parts, what it is called
    pub const COLOUR: u32 = 0x5BDC_13E3;
    pub const PARTS: u32 = 0xE89B_8540;
    pub const TITLE: u32 = 0x73B5_9518;
    pub const TITLE_NAME: u32 = 0x76E5_4C66;
    // of a choice: its paints, groups of parts with how often each is taken
    pub const PAINTS: u32 = 0x8C86_6829;
    pub const GROUPS: u32 = 0x59A5_9C3E;
    pub const CHOICES: u32 = 0xA12F_F3A2;
    pub const CHOICE: u32 = 0x8E66_12BF;
    pub const WEIGHT: u32 = 0xDC73_2774;
    // of a part: "slot", "elements", "features"
    pub const SLOT: u32 = 0x37A6_F9EF;
    pub const ELEMENTS: u32 = 0x7E5D_1612;
    pub const FEATURES: u32 = 0x61E1_E572;
    // of an element: "asset", its bone, the bones whose parts it takes the place of
    pub const ASSET: u32 = 0x8605_BF0E;
    pub const BONE: u32 = 0x079B_ABA7;
    pub const HIDES: u32 = 0x2B49_0AB7;
    // of a switch: what is shown if no key is set, and what for which key
    pub const DEFAULT: u32 = 0x89F7_B2C6;
    pub const OPTIONS: u32 = 0x9977_3916;
    pub const FOR_KEY: u32 = 0x3FFE_5FBC;
    pub const SHOWS: u32 = 0x5899_4E97;
    pub const AND_KEY: u32 = 0x295C_3278;
    pub const KEY: u32 = 0xC3AF_D061;
    pub const LIGHTS: u32 = 0x1FF6_A884;
}

/// The slots `rims`, `tyres` and `chassis`.
const RIMS: u32 = 0x5FBD_8E4D;
const TYRES: u32 = 0x85BE_39BE;
const CHASSIS: u32 = 0xD418_625E;
/// Magenta stands for a paint that is chosen elsewhere.
const NO_PAINT: [u8; 4] = [0xFF, 0x00, 0xFF, 0xFF];

struct Info {
    handling: u32,
    make: u32,
    all: Value,
}

struct Build {
    vehicle: u32,
    title: u32,
    paint: [u8; 4],
    parts: Vec<u32>,
}

struct Variety {
    vehicle: u32,
    paints: Vec<[u8; 4]>,
    /// Slots with parts and how often each is taken.
    groups: Vec<(u32, Vec<(u32, f64)>)>,
}

struct Part {
    slot: u32,
    elements: Vec<u32>,
    features: Vec<u32>,
}

struct Element {
    /// In 32 bits in the data for all vehicles, in 64 in a vehicle's own.
    model: u64,
    bone: u32,
    hides: Vec<u32>,
}

struct Switch {
    default: u32,
    /// The key, one more that has to be set (0 for none) and what is shown.
    options: Vec<[u32; 3]>,
}

/// The records of one vehicle's files, or of those for all.
#[derive(Default)]
struct Own {
    parts: BTreeMap<u32, Part>,
    elements: HashMap<u32, Element>,
    switches: BTreeMap<u32, Switch>,
    keys: HashMap<u32, u32>,
    wheels: HashMap<u32, Value>,
    lights: BTreeMap<u32, Value>,
    has_lights: HashMap<u32, Vec<u32>>,
}

#[derive(Default)]
pub struct Vehicles {
    infos: BTreeMap<u32, Info>,
    builds: Vec<Build>,
    varieties: Vec<Variety>,
    /// What a way to build a vehicle is called: the label of a text.
    titles: HashMap<u32, u32>,
    /// By the vehicle, 0 for what all share.
    own: BTreeMap<u32, Own>,
}

/// What else is known, to make the list of vehicles with.
pub struct Known<'a> {
    pub words: Words<'a>,
    /// The name of a model by its 64-bit hash.
    pub models: &'a dyn Fn(u64) -> Option<String>,
    /// The text with this label, in English.
    pub texts: &'a dyn Fn(u32) -> Option<String>,
    pub handling: &'a dyn Fn(u32) -> Option<Value>,
}

/// A number that some versions of the data keep as a float and others as a whole one.
fn weight(record: &Record) -> f64 {
    let bits: u32 = record.get(member::WEIGHT).unwrap_or(0);
    let float = f32::from_bits(bits);
    if bits < 1 << 20 { bits.into() } else if float.is_finite() { float.into() } else { 0.0 }
}

impl Vehicles {
    /// Takes what a file says of vehicles. `vehicle` is the hash of the name of the one whose file it is, 0 if it is for all.
    pub fn look(&mut self, contents: &[u8], first: usize, vehicle: u32, words: Words) -> Result<()> {
        let layout = Layout::any(contents, first)?;
        for info in layout.all(class::INFO) {
            let Some(name) = info.get(member::GAME_NAME).filter(|name| *name != 0) else { continue };
            let make = info.get(joaat_exact("vehicleMakeName")).unwrap_or(0);
            self.infos.entry(name).or_insert(Info { handling: info.get(member::HANDLING).unwrap_or(0), make, all: info.json(words)? });
        }
        self.builds.extend(layout.all(class::BUILD).filter_map(|build| Some(Build {
            vehicle: build.get(member::VEHICLE)?,
            title: build.get(member::TITLE).unwrap_or(0),
            paint: build.get(member::COLOUR)?,
            parts: build.names(member::PARTS).collect(),
        })));
        self.varieties.extend(layout.all(class::VARIETY).filter_map(|variety| Some(Variety {
            vehicle: variety.get(member::VEHICLE)?,
            paints: variety.names(member::PAINTS).map(u32::to_le_bytes).collect(),
            groups: variety.list(member::GROUPS).iter().map(|group| {
                let choices = group.list(member::CHOICES).iter().map(|choice| (choice.get(member::CHOICE).unwrap_or(0), weight(choice))).collect();
                (group.get(member::SLOT).unwrap_or(0), choices)
            }).collect(),
        })));
        self.titles.extend(layout.all(class::TITLE).filter_map(|title| Some((title.get::<u32>(member::TITLE_NAME)?, title.get::<u32>(joaat_exact("vehicleName"))?))));

        let own = self.own.entry(vehicle).or_default();
        let named = |class: u32| layout.all(class).filter_map(|record| Some((record.get::<u32>(member::NAME).filter(|name| *name != 0)?, record)));
        for (name, part) in named(class::PART) {
            own.parts.entry(name).or_insert_with(|| Part { slot: part.get(member::SLOT).unwrap_or(0), elements: part.names(member::ELEMENTS).collect(), features: part.names(member::FEATURES).collect() });
        }
        for (name, element) in named(class::ELEMENT) {
            // the member behind it says how many bits there are
            let model = if vehicle == 0 { element.get::<u32>(member::ASSET).map(u64::from) } else { element.get(member::ASSET) };
            own.elements.entry(name).or_insert_with(|| Element { model: model.unwrap_or(0), bone: element.get(member::BONE).unwrap_or(0), hides: element.names(member::HIDES).collect() });
        }
        for (name, switch) in named(class::SWITCH) {
            let option = |option: &Record| [member::FOR_KEY, member::AND_KEY, member::SHOWS].map(|member| option.get(member).unwrap_or(0));
            let mut options: Vec<[u32; 3]> = switch.list(member::OPTIONS).iter().map(option).collect();
            // one that needs two keys goes before one that needs the first of them only
            options.sort_by_key(|option| option[1] == 0);
            own.switches.entry(name).or_insert_with(|| Switch { default: switch.get(member::DEFAULT).unwrap_or(0), options });
        }
        own.keys.extend(named(class::KEY).filter_map(|(name, key)| Some((name, key.get(member::KEY)?))));
        own.has_lights.extend(named(class::HAS_LIGHTS).map(|(name, lights)| (name, lights.names(member::LIGHTS).collect())));
        for (name, wheels) in named(class::WHEELS) { own.wheels.insert(name, wheels.json(words)?); }
        for (name, lights) in named(class::LIGHTS) { own.lights.insert(name, lights.json(words)?); }
        Ok(())
    }

    fn find<T>(&self, vehicle: u32, of: impl Fn(&Own) -> Option<&T>) -> Option<&T> {
        self.own.get(&vehicle).and_then(&of).or_else(|| self.own.get(&0).and_then(&of))
    }

    /// The vehicle that records filed under `name` are for.
    fn owner(&self, filed: u32, models: &HashMap<u32, u32>) -> u32 {
        if self.infos.contains_key(&filed) {
            return filed;
        }
        let mut driven = self.infos.iter().filter(|(_, info)| info.handling == filed);
        if let (Some((vehicle, _)), None) = (driven.next(), driven.next()) {
            return *vehicle;
        }
        models.get(&filed).copied().unwrap_or(filed)
    }

    /// For names that no vehicle has: the vehicle whose model all the chassis filed under them are.
    fn by_chassis(&self) -> HashMap<u32, u32> {
        let mut found: HashMap<u32, BTreeSet<u32>> = HashMap::new();
        for build in self.builds.iter().filter(|build| !self.infos.contains_key(&build.vehicle)) {
            let chassis = build.parts.iter().filter_map(|part| self.find(build.vehicle, |own| own.parts.get(part))).filter(|part| part.slot == CHASSIS);
            let models = chassis.filter_map(|part| self.find(build.vehicle, |own| own.elements.get(part.elements.first()?))).map(|element| element.model as u32);
            found.entry(build.vehicle).or_default().extend(models);
        }
        found.into_iter().filter_map(|(filed, models)| match Vec::from_iter(models)[..] {
            [one] if self.infos.contains_key(&one) => Some((filed, one)),
            _ => None,
        }).collect()
    }

    fn part(&self, vehicle: u32, hash: u32, part: &Part, known: &Known) -> Value {
        let words = known.words;
        let element = |hash: &u32| {
            let element = self.find(vehicle, |own| own.elements.get(hash))?;
            let model = u32::try_from(element.model).ok().and_then(words).or_else(|| (known.models)(element.model)).unwrap_or_else(|| format!("0x{:X}", element.model));
            Some(json!({ "name": name(*hash, words), "model": model, "bone": name(element.bone, words), "hides": names(&element.hides, words) }))
        };
        let features = |find: &dyn Fn(&u32) -> Option<Value>| part.features.iter().filter_map(find).collect::<Vec<Value>>();
        let mut made = json!({ "name": name(hash, words), "slot": name(part.slot, words), "elements": part.elements.iter().filter_map(element).collect::<Vec<_>>() });
        for (what, list) in [
            ("sets", features(&|one| Some(name(*self.find(vehicle, |own| own.keys.get(one))?, words)))),
            ("wheels", features(&|one| self.find(vehicle, |own| own.wheels.get(one)).cloned())),
            ("switches", features(&|one| self.find(vehicle, |own| own.switches.get(one)).map(|_| name(*one, words)))),
            ("lights", features(&|one| Some(names(self.find(vehicle, |own| own.has_lights.get(one))?, words)))),
        ] {
            if !list.is_empty() { made[what] = list.into(); }
        }
        made
    }

    /// The parts that a vehicle has of its own or uses, by name.
    fn parts(&self, vehicle: u32, used: &BTreeSet<u32>, known: &Known) -> Value {
        let own: BTreeSet<u32> = self.own.get(&vehicle).map(|own| own.parts.keys().copied().collect()).unwrap_or_default();
        own.union(used).filter_map(|hash| {
            let mut made = self.part(vehicle, *hash, self.find(vehicle, |own| own.parts.get(hash))?, known);
            made["shared"] = (!own.contains(hash)).into();
            Some(made)
        }).collect()
    }

    pub fn json(&self, known: &Known) -> Value {
        let words = known.words;
        let by_chassis = self.by_chassis();
        let owner = |filed: u32| self.owner(filed, &by_chassis);
        let (mut builds, mut varieties): (BTreeMap<u32, Vec<&Build>>, BTreeMap<u32, Vec<&Variety>>) = Default::default();
        self.builds.iter().for_each(|build| builds.entry(owner(build.vehicle)).or_default().push(build));
        self.varieties.iter().for_each(|variety| varieties.entry(owner(variety.vehicle)).or_default().push(variety));
        let paint = |paint: &[u8; 4]| if *paint == NO_PAINT { Value::Null } else { json!(paint) };
        let all: BTreeSet<u32> = self.infos.keys().chain(builds.keys()).chain(varieties.keys()).copied().collect();
        let vehicles: Vec<Value> = all.into_iter().map(|vehicle| {
            let info = self.infos.get(&vehicle);
            let own_builds = builds.get(&vehicle).map_or(&[][..], |all| all);
            let used: BTreeSet<u32> = own_builds.iter().flat_map(|build| &build.parts).copied().collect();
            let slot = |build: &Build, slot: u32| build.parts.iter().find(|part| self.find(vehicle, |own| own.parts.get(part)).is_some_and(|part| part.slot == slot)).map_or(Value::Null, |part| name(*part, words));
            let title = |build: &Build| Some(build.title).filter(|title| *title != 0).and_then(|title| self.titles.get(&title).and_then(|label| (known.texts)(*label)).or_else(|| (known.texts)(title)));
            let filed: BTreeSet<u32> = own_builds.iter().map(|build| build.vehicle).chain(varieties.get(&vehicle).into_iter().flatten().map(|variety| variety.vehicle)).filter(|filed| *filed != vehicle).collect();
            json!({
                "name": name(vehicle, words), "hash": format!("{vehicle:08x}"),
                "display_name": (known.texts)(vehicle), "make": info.and_then(|info| (known.texts)(info.make)),
                "handling": info.and_then(|info| (known.handling)(info.handling)),
                "also_filed_under": names(&Vec::from_iter(filed), words),
                "builds": own_builds.iter().map(|build| json!({
                    "title": title(build), "paint": paint(&build.paint), "rim": slot(build, RIMS), "tyre": slot(build, TYRES), "parts": names(&build.parts, words),
                })).collect::<Value>(),
                "varieties": varieties.get(&vehicle).into_iter().flatten().map(|variety| {
                    // a paint that is there more often is taken more often
                    let mut paints: BTreeMap<[u8; 4], usize> = BTreeMap::new();
                    variety.paints.iter().for_each(|paint| *paints.entry(*paint).or_default() += 1);
                    json!({
                        "paints": paints.iter().map(|(colour, times)| json!({ "paint": paint(colour), "times": times })).collect::<Value>(),
                        "parts": variety.groups.iter().map(|(slot, choices)| json!({ "slot": name(*slot, words), "choices": choices.iter().map(|(part, weight)| json!([name(*part, words), weight])).collect::<Value>() })).collect::<Value>(),
                    })
                }).collect::<Value>(),
                "parts": self.parts(vehicle, &used, known),
                "switches": self.own.get(&vehicle).into_iter().flat_map(|own| &own.switches).map(|(switch, one)| json!({
                    "name": name(*switch, words), "shows": name(one.default, words),
                    "options": one.options.iter().map(|[key, and, shows]| json!({ "key": name(*key, words), "and": name(*and, words), "shows": name(*shows, words) })).collect::<Value>(),
                })).collect::<Value>(),
                "lights": self.own.get(&vehicle).into_iter().flat_map(|own| own.lights.values()).cloned().collect::<Value>(),
                "info": info.map(|info| info.all.clone()),
            })
        }).collect();
        let lights: Value = self.own.get(&0).into_iter().flat_map(|own| own.lights.values()).cloned().collect();
        json!({ "vehicles": vehicles, "shared_lights": lights })
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::joaat;
    use nyxara_formats::catalogue::vehicles::*;
    use nyxara_formats::pso::making::{item, Making, Put, Put::*};

    fn list(block: u32, count: u16) -> [Put; 4] {
        [Link(block, 0), Short(count), Short(count), Word(0)]
    }

    /// A vehicle with a build filed under its handling's name, whose bumper sets a key that switches its lamp.
    fn file() -> Vec<u8> {
        let mut parts = vec![Word(joaat("bumper_1")), Word(joaat("bumper_f"))];
        parts.extend(list(5, 1));
        parts.extend(list(6, 2));
        parts.extend([Word(joaat("rim_9")), Word(RIMS)]);
        parts.extend(list(0, 0));
        parts.extend(list(0, 0));
        Making::default()
            .class(class::INFO, 12, &[(member::GAME_NAME, 0, 21, 0, 0), (member::HANDLING, 4, 21, 0, 0), (joaat_exact("vehicleMakeName"), 8, 21, 0, 0)])
            .class(class::BUILD, 24, &[(member::VEHICLE, 0, 21, 0, 0), (member::COLOUR, 4, 21, 0, 0), (member::PARTS, 8, 82, 3, 0), item(21, 0)])
            .class(class::PART, 40, &[(member::NAME, 0, 21, 0, 0), (member::SLOT, 4, 21, 0, 0), (member::ELEMENTS, 8, 82, 4, 0), (member::FEATURES, 24, 82, 4, 0), item(21, 0)])
            .class(class::ELEMENT, 16, &[(member::NAME, 0, 21, 0, 0), (member::BONE, 4, 21, 0, 0), (member::ASSET, 8, 23, 0, 0)])
            .class(class::KEY, 8, &[(member::NAME, 0, 21, 0, 0), (member::KEY, 4, 21, 0, 0)])
            .class(class::SWITCH, 24, &[(member::NAME, 0, 21, 0, 0), (member::DEFAULT, 4, 21, 0, 0), (member::OPTIONS, 8, 82, 3, 0), item(5, 0x77)])
            .class(0x77, 12, &[(member::FOR_KEY, 0, 21, 0, 0), (member::SHOWS, 4, 21, 0, 0), (member::AND_KEY, 8, 21, 0, 0)])
            .block(class::INFO, &[Word(joaat("comet")), Word(joaat("comet_drive")), Word(joaat("maker"))])
            .block(class::BUILD, &[Word(joaat("comet_drive")), Word(0xFF00_00AA), Link(3, 0), Short(2), Short(2), Word(0)])
            .block(21, &[Word(joaat("bumper_1")), Word(joaat("rim_9"))])
            .block(class::PART, &parts)
            .block(21, &[Word(joaat("lamp"))])
            .block(21, &[Word(joaat("key_mod")), Word(joaat("switch"))])
            .block(class::ELEMENT, &[Word(joaat("lamp")), Word(joaat("chassis")), Word(0x55), Word(0x66)])
            .block(class::KEY, &[Word(joaat("key_mod")), Word(joaat("wide"))])
            .block(class::SWITCH, &[Word(joaat("switch")), Word(joaat("lamp")), Link(10, 0), Short(2), Short(2), Word(0)])
            .block(0x77, &[Word(joaat("wide")), Word(joaat("lamp")), Word(0), Word(joaat("wide")), Word(0), Word(joaat("more"))])
            .file(1)
    }

    #[test]
    fn a_vehicle_with_all_that_is_its_own() {
        const WORDS: [&str; 13] = ["comet", "comet_drive", "maker", "bumper_1", "bumper_f", "rim_9", "lamp", "chassis", "key_mod", "switch", "wide", "more", "rims"];
        let words = |hash: u32| WORDS.into_iter().find(|word| joaat(word) == hash).map(String::from);
        let mut all = Vehicles::default();
        all.look(&file(), 0, joaat("comet"), &words).unwrap();
        let known = Known {
            words: &words,
            models: &|hash| (hash == 0x66_0000_0055).then(|| "comet_lamp".into()),
            texts: &|label| (label == joaat("comet")).then(|| "Comet".into()),
            handling: &|hash| (hash == joaat("comet_drive")).then(|| json!({ "steering_lock": 0.7 })),
        };
        let made = all.json(&known);
        let comet = &made["vehicles"][0];
        assert_eq!((made["vehicles"].as_array().unwrap().len(), &comet["name"], &comet["display_name"], &comet["handling"]["steering_lock"]), (1, &json!("comet"), &json!("Comet"), &json!(0.7)));
        assert_eq!((&comet["also_filed_under"], &comet["builds"][0]["paint"], &comet["builds"][0]["rim"]), (&json!(["comet_drive"]), &json!([0xAA, 0, 0, 0xFF]), &json!("rim_9")));
        let bumper = comet["parts"].as_array().unwrap().iter().find(|part| part["name"] == "bumper_1").unwrap();
        assert_eq!((&bumper["sets"], &bumper["switches"], &bumper["elements"][0]["model"], &bumper["shared"]), (&json!(["wide"]), &json!(["switch"]), &json!("comet_lamp"), &json!(false)));
        // what needs two keys comes first
        assert_eq!((&comet["switches"][0]["options"][0]["and"], &comet["switches"][0]["options"][1]["shows"]), (&json!("more"), &json!("lamp")));
    }
}
