//! How vehicles drive. A record has a name, the name of the record it is made from, and components: one for the engine, one for
//! the suspension and so on, each of a class of its own. What a record does not say, the one it is made from does.

use nyxara_core::error::Result;
use nyxara_core::hash::joaat_exact;
use nyxara_formats::catalogue::{name, names};
use nyxara_formats::pso::{Layout, Words};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const NAME: u32 = 0x93DB_5464;
const BASE: u32 = 0x49A0_1A86;
const COMPONENTS: u32 = 0x41C8_DEC7;
/// How far the suspension lifts the vehicle, in metres.
const RAISE: u32 = 0xF413_4B36;

/// What a component is about, by a member that only this sort has.
const SORTS: [(&str, &str); 10] = [
    ("fMass", "chassis"), ("fGearRatios", "drivetrain"), ("fOilVolume", "engine"), ("fPetrolTankVolume", "fuel"), ("fSteeringLock", "wheels"), ("fSuspensionCompDamp", "suspension"),
    ("fThrust", "flying"), ("fLiftMult", "flying"), ("fCollisionDamageMult", "damage"), ("fGearDoorFrontOpen", "landing gear"),
];
/// The angles of open doors over a landing gear.
const DOORS: [(&str, &str); 4] = [("front", "fGearDoorFrontOpen"), ("rear", "fGearDoorRearOpen"), ("rear_second", "fGearDoorRearOpen2"), ("rear_middle", "fGearDoorRearMOpen")];

/// The most records in a line: more would be a circle.
const LONGEST: usize = 16;

struct Handling {
    base: u32,
    /// The largest angle of the wheels that steer, in radians.
    steering: Option<f32>,
    raise: Option<f32>,
    doors: Option<[f32; 4]>,
    components: Vec<Value>,
}

#[derive(Default)]
pub struct All(BTreeMap<u32, Handling>);

impl All {
    /// Takes the records of a file, if it has any.
    pub fn look(&mut self, contents: &[u8], first: usize, words: Words) -> Result<()> {
        let layout = Layout::any(contents, first)?;
        for record in layout.all_with(&[NAME, COMPONENTS]) {
            let components = record.list(COMPONENTS);
            let number = |member: u32| components.iter().find_map(|component| component.get::<f32>(member)).filter(|number| number.is_finite());
            let doors = components.iter().find(|component| component.has(joaat_exact(DOORS[0].1)));
            let one = Handling {
                base: record.get(BASE).unwrap_or(0),
                steering: number(joaat_exact("fSteeringLock")),
                raise: number(RAISE),
                doors: doors.map(|gear| DOORS.map(|(_, member)| gear.get(joaat_exact(member)).unwrap_or(0.0))),
                components: components.iter().filter_map(|component| {
                    let mut made = component.json(words).ok()?;
                    if let Some((_, sort)) = SORTS.iter().find(|(member, _)| component.has(joaat_exact(member))) { made["$sort"] = (*sort).into(); }
                    Some(made)
                }).collect(),
            };
            if let Some(name) = record.get(NAME).filter(|name| *name != 0) { self.0.entry(name).or_insert(one); }
        }
        Ok(())
    }

    /// A record and those it is made from, itself first.
    fn line(&self, name: u32) -> impl Iterator<Item = (u32, &Handling)> {
        let next = |name: u32| self.0.get(&name).map(|one| (name, one));
        std::iter::successors(next(name), move |(own, one)| next(one.base).filter(|(base, _)| base != own)).take(LONGEST)
    }

    /// What a vehicle with this handling does, with what comes from the records it is made from.
    pub fn of(&self, name: u32) -> Option<Value> {
        self.0.get(&name)?;
        let find = |of: fn(&Handling) -> Option<f32>| self.line(name).find_map(|(_, one)| of(one));
        let doors = self.line(name).find_map(|(_, one)| one.doors);
        Some(json!({
            "steering_lock": find(|one| one.steering), "suspension_raise": find(|one| one.raise),
            "gear_doors": doors.map(|angles| DOORS.iter().zip(angles).map(|((door, _), angle)| (door.to_string(), angle.into())).collect::<Map<String, Value>>()),
        }))
    }

    pub fn json(&self, words: Words) -> Vec<Value> {
        self.0.iter().map(|(hash, one)| {
            let line: Vec<u32> = self.line(*hash).skip(1).map(|(name, _)| name).collect();
            json!({ "name": name(*hash, words), "hash": format!("{hash:08x}"), "made_from": names(&line, words), "all": self.of(*hash), "components": one.components })
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::joaat;
    use nyxara_formats::catalogue::handling::*;
    use nyxara_formats::pso::making::{item, Making, Put::*};

    #[test]
    fn what_is_missing_comes_from_the_base() {
        let (record, wheels, gear) = (0x11, 0x22, 0x33);
        // links are kind 7 and lists kind 82
        let file = Making::default()
            .class(record, 24, &[(NAME, 0, 21, 0, 0), (BASE, 4, 21, 0, 0), (COMPONENTS, 8, 82, 3, 0), item(7, 0)])
            .class(wheels, 8, &[(joaat_exact("fSteeringLock"), 0, 33, 0, 0), (RAISE, 4, 33, 0, 0)])
            .class(gear, 4, &[(joaat_exact("fGearDoorFrontOpen"), 0, 33, 0, 0)])
            .block(record, &[
                Word(joaat("base")), Word(joaat("sport")), Link(2, 0), Short(2), Short(2), Word(0),
                Word(joaat("sport")), Word(joaat("base")), Link(3, 0), Short(1), Short(1), Word(0),
            ])
            .block(7, &[Link(4, 0), Link(5, 0)])
            .block(7, &[Link(4, 8)])
            .block(wheels, &[Float(0.5), Float(0.25), Float(0.75), Float(0.0)])
            .block(gear, &[Float(1.5)])
            .file(1);
        let mut all = All::default();
        all.look(&file, 0, &|_| None).unwrap();
        let (base, sport) = (all.of(joaat("base")).unwrap(), all.of(joaat("sport")).unwrap());
        assert_eq!((&base["steering_lock"], &base["gear_doors"]["front"]), (&json!(0.5), &json!(1.5)));
        // the two are made from each other, which must not go on for ever
        assert_eq!((&sport["steering_lock"], &sport["gear_doors"]["front"], all.of(1)), (&json!(0.75), &json!(1.5), None));
        let made = all.json(&|hash| ["base", "sport"].into_iter().find(|word| joaat(word) == hash).map(String::from));
        let sport = made.iter().find(|one| one["name"] == "sport").unwrap();
        assert_eq!((&sport["made_from"][0], &sport["components"][0]["$sort"]), (&json!("base"), &json!("wheels")));
    }
}
