//! Which parts each weapon can have and which it comes with. A set of parts lists for each slot what can be there, each with a
//! condition: the first part whose condition is met is fitted. Conditions ask for modifications, and a preset is a list of
//! modifications for a weapon. A modification can stand for a bundle of others, and can give a slot a finish.

use nyxara_core::error::Result;
use nyxara_core::hash::joaat_exact;
use nyxara_formats::catalogue::{name, names};
use nyxara_formats::pso::{Layout, Record, Words};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

mod class {
    /// A part by the name that the sets have for it.
    pub const PART: u32 = 0x8549_2DC3;
    pub const SET: u32 = 0x5AD6_772F;
    /// Which set all weapons of a type have, and a weapon.
    pub const TYPE: u32 = 0x454C_2E3B;
    pub const WEAPON: u32 = 0xBC92_474A;
    pub const MODIFICATION: u32 = 0xA579_1C62;
    pub const BUNDLE: u32 = 0x349A_32AD;
    pub const FINISH: u32 = 0x6724_161C;
    pub const PRESET: u32 = 0x8D69_0CCF;

    // the conditions
    pub const FITTED: u32 = 0x38D9_AD3A;
    pub const ALL: u32 = 0xE6B9_CF20;
    pub const ANY: u32 = 0xFED5_F24B;
    pub const NOT: u32 = 0x53EB_52D6;
    pub const NAMED: u32 = 0xF91D_F340;
}

mod member {
    pub const MODEL: u32 = 0x873E_F899;
    pub const SET: u32 = 0x20FA_4150;
    pub const PART: u32 = 0xCAC8_083D;
    pub const SLOT: u32 = 0x5CCE_FFC2;
    pub const FINISH_SLOT: u32 = 0xC763_EDB4;
    pub const SURFACE: u32 = 0x14B0_64C2;
    pub const FEATURES: u32 = 0xC897_AF02;
    pub const WEAPON: u32 = 0xBA46_6B50;
    pub const MODIFICATION: u32 = 0x285C_CECA;
    pub const WEAR: u32 = 0x8DCD_A3B5;
    pub const PICKUP: u32 = 0xAB58_157D;
    /// "Key" and "Item" of a pair.
    pub const KEY: u32 = 0x6098_A50E;
    pub const VALUE: u32 = 0x063F_A3F2;
}

/// `root`: the slot of the weapon's own model.
const ROOT: u32 = 0xC090_AFAD;
/// How deep conditions can be in each other; more is a circle.
const DEEPEST: usize = 24;

/// A member that has a hash of its own in some versions of the data, and its name's in others.
fn hash(record: &Record, member: u32, called: &str) -> u32 {
    record.get(member).or_else(|| record.get(joaat_exact(called))).unwrap_or(0)
}

fn hashes(record: &Record, called: &str) -> Vec<u32> {
    record.names(joaat_exact(called)).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Always,
    /// One of a class that is not known. It is never met, so that a part behind it is taken.
    Unknown,
    Fitted(u32),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    /// The one that the set has under this name.
    Named(u32),
}

impl Condition {
    fn read(record: Option<Record>, depth: usize) -> Condition {
        let Some(record) = record else { return Condition::Always };
        if depth == DEEPEST {
            return Condition::Unknown;
        }
        let entries = || record.list(joaat_exact("Entries")).into_iter().map(|entry| Condition::read(Some(entry), depth + 1)).collect();
        match record.class {
            class::FITTED => Condition::Fitted(hash(&record, member::MODIFICATION, "Mod")),
            class::ALL => Condition::All(entries()),
            class::ANY => Condition::Any(entries()),
            class::NOT => Condition::Not(Box::new(Condition::read(record.linked(joaat_exact("Condition")), depth + 1))),
            class::NAMED => Condition::Named(hash(&record, joaat_exact("Expression"), "Expression")),
            _ => Condition::Unknown,
        }
    }

    /// Whether it is met with these modifications. None where a circle or something unknown leaves that open.
    fn met(&self, fitted: &HashSet<u32>, named: &HashMap<u32, Condition>, depth: usize) -> Option<bool> {
        let of = |one: &Condition| one.met(fitted, named, depth + 1);
        // one that is open leaves the answer open, unless another one settles it
        let settle = |list: &[Condition], by: bool| {
            let answers: Vec<Option<bool>> = list.iter().map(of).collect();
            if answers.contains(&Some(by)) { Some(by) } else if answers.contains(&None) { None } else { Some(!by) }
        };
        match self {
            _ if depth > DEEPEST => None,
            Condition::Always => Some(true),
            Condition::Unknown => None,
            Condition::Fitted(one) => Some(fitted.contains(one)),
            Condition::All(list) => settle(list, false),
            Condition::Any(list) => settle(list, true),
            Condition::Not(one) => of(one).map(|met| !met),
            Condition::Named(one) => of(named.get(one)?),
        }
    }

    fn json(&self, words: Words) -> Value {
        let list = |list: &[Condition]| list.iter().map(|one| one.json(words)).collect::<Value>();
        match self {
            Condition::Always => Value::Null,
            Condition::Unknown => json!({ "unknown": true }),
            Condition::Fitted(one) => json!({ "fitted": name(*one, words) }),
            Condition::All(all) => json!({ "all": list(all) }),
            Condition::Any(any) => json!({ "any": list(any) }),
            Condition::Not(one) => json!({ "not": one.json(words) }),
            Condition::Named(one) => json!({ "named": name(*one, words) }),
        }
    }
}

#[derive(Default)]
struct Set {
    named: HashMap<u32, Condition>,
    /// Each slot with the parts that can be there.
    slots: Vec<(u32, Vec<(u32, Condition)>)>,
}

struct Preset {
    name: u32,
    weapon: u32,
    modifications: Vec<u32>,
    wear: u8,
    pickup: u32,
}

#[derive(Default)]
pub struct Weapons {
    models: HashMap<u32, u32>,
    sets: BTreeMap<u32, Set>,
    types: HashMap<u32, u32>,
    /// The set and the type of each.
    weapons: HashMap<u32, (u32, u32)>,
    features: HashMap<u32, Vec<u32>>,
    bundles: HashMap<u32, Vec<u32>>,
    /// The slot and the surface.
    finishes: HashMap<u32, (u32, u32)>,
    presets: Vec<Preset>,
}

/// A preset as the parts it comes to. All are hashes of names, 0 for none.
#[derive(Debug, PartialEq)]
pub struct Build {
    pub name: u32,
    pub weapon: u32,
    /// The weapon's own model.
    pub root: u32,
    /// The slot, the model and the finish of each part.
    pub parts: Vec<(u32, u32, u32)>,
    /// How worn it is, from 0 to 255.
    pub wear: u8,
    pub pickup: u32,
}

impl Weapons {
    /// Takes what a file says of weapons, if it says anything.
    pub fn look(&mut self, contents: &[u8], first: usize) -> Result<()> {
        let layout = Layout::any(contents, first)?;
        let all = |class: u32| layout.all(class).filter_map(|record| Some((record.get::<u32>(joaat_exact("Name")).filter(|name| *name != 0)?, record)));
        self.models.extend(all(class::PART).map(|(name, record)| (name, record.get(member::MODEL).unwrap_or(0))).filter(|part| part.1 != 0));
        self.types.extend(all(class::TYPE).map(|(name, record)| (name, record.get(member::SET).unwrap_or(0))));
        self.weapons.extend(all(class::WEAPON).map(|(name, record)| (name, (record.get(member::SET).unwrap_or(0), hash(&record, joaat_exact("WeaponType"), "WeaponType")))));
        self.bundles.extend(all(class::BUNDLE).map(|(name, record)| (name, hashes(&record, "Mods"))));
        self.features.extend(all(class::MODIFICATION).map(|(name, record)| {
            let features: Vec<u32> = record.names(member::FEATURES).collect();
            (name, if features.is_empty() { hashes(&record, "Features") } else { features })
        }));
        self.finishes.extend(all(class::FINISH).map(|(name, record)| (name, (hash(&record, member::FINISH_SLOT, "ElementSlot"), hash(&record, member::SURFACE, "Surface")))).filter(|finish| finish.1.1 != 0));
        self.presets.extend(all(class::PRESET).map(|(name, record)| Preset {
            name,
            weapon: hash(&record, member::WEAPON, "Spec"),
            modifications: hashes(&record, "Mods"),
            wear: record.inner(member::WEAR).and_then(|wear| wear.get(joaat_exact("WeatheringLevel"))).unwrap_or(0),
            pickup: record.get(member::PICKUP).unwrap_or(0),
        }));
        for (name, record) in all(class::SET) {
            let option = |option: Record| (hash(&option, member::PART, "Element"), Condition::read(option.linked(joaat_exact("Condition")), 0));
            let slot = |entry: Record| (hash(&entry, member::SLOT, "Slot"), entry.list(joaat_exact("Options")).into_iter().map(option).collect());
            self.sets.insert(name, Set {
                named: record.pairs(joaat_exact("Expressions")).iter().filter_map(|pair| {
                    let value = if pair.has(member::VALUE) { member::VALUE } else { joaat_exact("value") };
                    Some((pair.get(member::KEY).or_else(|| pair.get(joaat_exact("key")))?, Condition::read(pair.linked(value), 0)))
                }).collect(),
                slots: record.list(joaat_exact("Entries")).into_iter().map(slot).collect(),
            });
        }
        Ok(())
    }

    fn set_of(&self, weapon: u32) -> Option<&Set> {
        let (own, sort) = self.weapons.get(&weapon)?;
        self.sets.get(own).or_else(|| self.sets.get(self.types.get(sort)?))
    }

    /// These modifications with all that their bundles have.
    fn unfold(&self, modifications: &[u32]) -> HashSet<u32> {
        let (mut all, mut open) = (HashSet::new(), modifications.to_vec());
        while let Some(one) = open.pop() {
            if all.insert(one) {
                open.extend(self.features.get(&one).into_iter().flatten().filter_map(|feature| self.bundles.get(feature)).flatten());
            }
        }
        all
    }

    /// The parts that a weapon has with these modifications.
    fn fit(&self, set: &Set, modifications: &[u32]) -> (u32, Vec<(u32, u32, u32)>) {
        let fitted = self.unfold(modifications);
        // in the order of the hashes, so that it is the same every time
        let mut sorted: Vec<&u32> = fitted.iter().collect();
        sorted.sort_unstable();
        let finishes: HashMap<u32, u32> = sorted.into_iter().filter_map(|one| self.features.get(one)).flatten().filter_map(|feature| self.finishes.get(feature)).copied().collect();
        let (mut root, mut parts) = (0, Vec::new());
        for (slot, options) in &set.slots {
            let Some((part, _)) = options.iter().find(|option| option.1.met(&fitted, &set.named, 0) == Some(true)) else { continue };
            match self.models.get(part) {
                Some(model) if *slot == ROOT => root = *model,
                Some(model) => parts.push((*slot, *model, finishes.get(slot).copied().unwrap_or(0))),
                None => {}
            }
        }
        (root, parts)
    }

    /// All presets as the parts they come to.
    pub fn builds(&self) -> Vec<Build> {
        self.presets.iter().filter_map(|preset| {
            let (root, parts) = self.fit(self.set_of(preset.weapon)?, &preset.modifications);
            (root != 0).then_some(Build { name: preset.name, weapon: preset.weapon, root, parts, wear: preset.wear, pickup: preset.pickup })
        }).collect()
    }

    /// For each weapon's own model the parts that can be on it, by slots.
    pub fn choices(&self) -> BTreeMap<u32, BTreeMap<u32, Vec<u32>>> {
        let mut all: BTreeMap<u32, BTreeMap<u32, Vec<u32>>> = BTreeMap::new();
        for set in self.sets.values() {
            let models = |options: &[(u32, Condition)]| options.iter().filter_map(|option| self.models.get(&option.0).copied()).collect::<Vec<u32>>();
            let Some(&root) = set.slots.iter().filter(|slot| slot.0 == ROOT).flat_map(|slot| models(&slot.1)).collect::<Vec<_>>().first() else { continue };
            for (slot, options) in set.slots.iter().filter(|slot| slot.0 != ROOT) {
                let known = all.entry(root).or_default().entry(*slot).or_default();
                for model in models(options) {
                    if !known.contains(&model) { known.push(model); }
                }
            }
        }
        all
    }

    pub fn json(&self, words: Words) -> Vec<Value> {
        let builds = self.builds();
        let mut roots = self.choices();
        for build in &builds { roots.entry(build.root).or_default(); }
        roots.into_iter().map(|(root, slots)| json!({
            "model": name(root, words), "hash": format!("{root:08x}"),
            "slots": slots.iter().filter(|slot| !slot.1.is_empty()).map(|(slot, parts)| json!({ "slot": name(*slot, words), "parts": names(parts, words) })).collect::<Value>(),
            "presets": builds.iter().filter(|build| build.root == root).map(|build| json!({
                "name": name(build.name, words), "weapon": name(build.weapon, words), "wear": f32::from(build.wear) / 255.0, "pickup": name(build.pickup, words),
                "parts": build.parts.iter().map(|(slot, model, finish)| json!({ "slot": name(*slot, words), "model": name(*model, words), "finish": name(*finish, words) })).collect::<Value>(),
            })).collect::<Value>(),
        })).collect()
    }

    /// The sets with the conditions of each part, as the game has them.
    pub fn conditions(&self, words: Words) -> Vec<Value> {
        self.sets.iter().map(|(set, one)| {
            let named: serde_json::Map<String, Value> = one.named.iter().map(|(hash, condition)| (nyxara_formats::pso::named(*hash, words), condition.json(words))).collect();
            let slots: Value = one.slots.iter().map(|(slot, options)| json!({
                "slot": name(*slot, words),
                "options": options.iter().map(|(part, condition)| json!({ "part": name(*part, words), "model": name(self.models.get(part).copied().unwrap_or(0), words), "if": condition.json(words) })).collect::<Value>(),
            })).collect();
            json!({ "set": name(*set, words), "named": named, "slots": slots })
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::catalogue::weapons::*;

    fn weapons() -> Weapons {
        let mut all = Weapons::default();
        all.models.extend([(1, 101), (2, 102), (3, 103), (4, 104)]);
        let slots = vec![
            (ROOT, vec![(1, Condition::Always)]),
            (50, vec![(9, Condition::Unknown), (2, Condition::Fitted(71)), (3, Condition::Always)]),
            (51, vec![(4, Condition::Named(60))]),
        ];
        // the fourth part needs one modification and not another
        let named = HashMap::from([(60, Condition::All(vec![Condition::Fitted(72), Condition::Not(Box::new(Condition::Fitted(73)))]))]);
        all.sets.insert(5, Set { named, slots });
        all.types.insert(6, 5);
        all.weapons.insert(7, (0, 6));
        all.features.extend([(70, vec![80, 81])]);
        all.bundles.insert(80, vec![71, 72, 70]);
        all.finishes.insert(81, (50, 900));
        let preset = |name, modifications| Preset { name, weapon: 7, modifications, wear: 51, pickup: 0 };
        all.presets = vec![preset(20, vec![]), preset(21, vec![70]), preset(22, vec![70, 73]), Preset { weapon: 8, ..preset(23, vec![]) }];
        all
    }

    #[test]
    fn presets_become_parts() {
        let builds = weapons().builds();
        assert_eq!(builds.iter().map(|build| (build.name, build.root, &build.parts[..])).collect::<Vec<_>>(), [
            (20, 101, &[(50, 103, 0)][..]), (21, 101, &[(50, 102, 900), (51, 104, 0)]), (22, 101, &[(50, 102, 900)]),
        ]);
        let made = weapons().json(&|_| None);
        assert_eq!((made.len(), &made[0]["slots"][0]["parts"], &made[0]["presets"][1]["wear"]), (1, &json!(["0x00000066", "0x00000067"]), &json!(0.2f32)));
        assert_eq!(weapons().conditions(&|_| None)[0]["slots"][2]["options"][0]["if"], json!({ "named": "0x0000003C" }));
    }

    #[test]
    fn conditions_that_go_in_circles_stay_open() {
        let named = HashMap::from([(1, Condition::Named(2)), (2, Condition::Not(Box::new(Condition::Named(1))))]);
        let met = |one: Condition| one.met(&HashSet::from([5]), &named, 0);
        assert_eq!([met(Condition::Named(1)), met(Condition::Named(9)), met(Condition::Any(vec![Condition::Unknown, Condition::Fitted(5)])), met(Condition::All(vec![]))], [None, None, Some(true), Some(true)]);
        assert_eq!([met(Condition::Any(vec![])), met(Condition::Any(vec![Condition::Unknown])), met(Condition::Not(Box::new(Condition::Fitted(6))))], [Some(false), None, Some(true)]);
    }

    /// The same from a file: a set with a named condition, a part, a weapon and a preset.
    #[test]
    fn a_file_reads() {
        use nyxara_formats::pso::making::{item, Making, Put::*};
        let of = joaat_exact;
        let (entry, option, pair) = (0x91, 0x92, 0x93);
        let list = |at: usize, count: u16| [Link(at as u32, 0), Short(count), Short(count), Word(0)];
        let mut set = vec![Word(5), Word(0)];
        set.extend(list(2, 2));
        set.extend([Raw(vec![0; 8]), Link(5, 0), Short(1), Short(1), Word(0)]);
        let mut entries = vec![Word(ROOT), Word(0)];
        entries.extend(list(3, 1));
        entries.extend([Word(50), Word(0)]);
        entries.extend(list(4, 2));
        let file = Making::default()
            .class(class::SET, 48, &[(of("Name"), 0, 21, 0, 0), (of("Entries"), 8, 82, 3, 0), (of("Expressions"), 24, 113, 0, 0), item(5, entry)])
            .class(entry, 24, &[(member::SLOT, 0, 21, 0, 0), (of("Options"), 8, 82, 2, 0), item(5, option)])
            .class(option, 16, &[(member::PART, 0, 21, 0, 0), (of("Condition"), 8, 7, 0, 0)])
            .class(pair, 16, &[(member::KEY, 0, 21, 0, 0), (member::VALUE, 8, 7, 0, 0)])
            .class(class::FITTED, 4, &[(member::MODIFICATION, 0, 21, 0, 0)])
            .class(class::NAMED, 4, &[(of("Expression"), 0, 21, 0, 0)])
            .class(class::PART, 8, &[(of("Name"), 0, 21, 0, 0), (member::MODEL, 4, 21, 0, 0)])
            .class(class::WEAPON, 8, &[(of("Name"), 0, 21, 0, 0), (member::SET, 4, 21, 0, 0)])
            .class(class::PRESET, 24, &[(of("Name"), 0, 21, 0, 0), (member::WEAPON, 4, 21, 0, 0), (of("Mods"), 8, 82, 3, 0), item(21, 0)])
            .block(class::SET, &set)
            .block(entry, &entries)
            .block(option, &[Word(1), Word(0), Link(0, 0)])
            .block(option, &[Word(2), Word(0), Link(6, 0), Word(3), Word(0), Link(0, 0)])
            .block(pair, &[Word(60), Word(0), Link(7, 0)])
            .block(class::NAMED, &[Word(60)])
            .block(class::FITTED, &[Word(71)])
            .block(class::PART, &[Word(1), Word(101), Word(2), Word(102), Word(3), Word(103)])
            .block(class::WEAPON, &[Word(7), Word(5)])
            .block(class::PRESET, &[Word(20), Word(7), Link(11, 0), Short(1), Short(1), Word(0), Word(21), Word(7), Link(0, 0), Short(0), Short(0), Word(0)])
            .block(21, &[Word(71)])
            .file(1);
        let mut all = Weapons::default();
        all.look(&file, 0).unwrap();
        assert_eq!(all.builds().iter().map(|build| (build.name, build.root, &build.parts[..])).collect::<Vec<_>>(), [(20, 101, &[(50, 102, 0)][..]), (21, 101, &[(50, 103, 0)])]);
        assert_eq!(all.choices(), BTreeMap::from([(101, BTreeMap::from([(50, vec![102, 103])]))]));
    }
}
