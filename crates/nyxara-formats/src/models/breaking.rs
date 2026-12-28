//! How things break: the physics in the files of things that come apart (type `ft`: lamps, fences, cars).
//!
//! The file starts with addresses of its body (+0x10), its drawable (+0x18), its groups (+0x20) and its pieces (+0x28), and has the
//! number of groups (u16 +0x34) and of pieces (u16 +0x36).
//!
//! - The body has the mass of all (f32 +0x4C) and one divided by it (+0x5C), how hard it is to turn (+0x40), and at +0x60 four numbers:
//!   how much it falls, the highest speeds of moving and turning, how well it floats.
//! - A group, 112 bytes, is what comes off as one: flags (u32 +0 and +4), its name (+8), at +0x10 numbers of 16 bits (its bone, -, its
//!   first group, the group it hangs on, how many hang on it, its first piece and the one behind its last), at +0x28 its 36 numbers of
//!   16 bits: how much it takes to break it, how much of a push goes on to its neighbours, and so on.
//! - A piece, 80 bytes, has its turn (+0), its place at its bone (+0x10), its mass (+0x2C) and its group (u16 +0x48).
//! - The drawable leads (+0x90) to how far its joints turn (u16 +0x28 of them at +0x30) and slide (+0x38 at +0x40): 48 bytes each, the
//!   least and the most for each axis and the name of the bone.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{half, Resource};
use nyxara_formats::pso::named;
use serde_json::{json, Map, Value};

const GROUP: usize = 0x70;
const PIECE: usize = 0x50;
const JOINT: usize = 0x30;
const NONE: u16 = 0xFFFF;
/// What is known of the 36 numbers of a group.
const NUMBERS: [(usize, &str); 18] = [
    (0, "breaks_at"), (1, "push_goes_up"), (2, "push_goes_down"), (3, "vanishes_chance"), (4, "least_force_that_hurts"), (5, "health"), (6, "health_against_weapons"), (7, "joint_stiffness"),
    (11, "motor_force"), (13, "joint_limit_strength"), (17, "by_fists"), (18, "by_weapons"), (19, "by_vehicles"), (20, "by_people"), (22, "by_falling_people"), (23, "by_explosions"), (24, "by_objects"), (35, "by_bikes"),
];
/// What is known of its flags, in the first of the two words.
const FLAGS: [(u32, &str); 8] = [
    (0, "breaks_when_hurt"), (1, "glass"), (2, "hurt_when_broken"), (3, "ignores_vehicles"), (8, "breaks_with_what_it_hangs_on"), (11, "motor"), (14, "vanishes_when_broken"), (16, "passes_the_ground_until_broken"),
];

fn finite<const N: usize>(numbers: [f32; N]) -> Result<[f32; N]> {
    ensure!(numbers.iter().all(|number| number.is_finite()), "a number that is none");
    Ok(numbers)
}

fn joints(file: &Resource, drawable: usize, words: &dyn Fn(u32) -> Option<String>) -> Result<Map<String, Value>> {
    let mut all = Map::new();
    let Some(place) = file.pointer(drawable + 0x90)? else { return Ok(all) };
    for (at, called) in [(0x28, "turn"), (0x38, "slide")] {
        let count = usize::from(file.get::<u16>(place + at)?);
        let Some(list) = file.pointer(place + at + 8)?.filter(|_| count > 0) else { continue };
        for joint in 0..count {
            let at = list + joint * JOINT;
            let limits = [finite(file.get::<[f32; 3]>(at)?)?, finite(file.get::<[f32; 3]>(at + 0x10)?)?];
            let bone = named(file.get(at + 0x20)?, words);
            all.entry(bone).or_insert_with(|| json!({}))[called] = json!({ "least": limits[0], "most": limits[1] });
        }
    }
    Ok(all)
}

/// The physics of a file as JSON; None if it has none.
pub fn read(bytes: &[u8], first: usize, words: &dyn Fn(u32) -> Option<String>) -> Result<Option<Value>> {
    let file = Resource::new(bytes, first);
    let [groups, pieces] = file.get::<[u16; 2]>(0x34)?.map(usize::from);
    let (Some(body), Some(group_list), Some(piece_list)) = (file.pointer(0x10)?, file.pointer(0x20)?, file.pointer(0x28)?) else { return Ok(None) };
    if groups == 0 || pieces == 0 { return Ok(None); }
    let [mass, inverse] = [file.get::<f32>(body + 0x4C)?, file.get::<f32>(body + 0x5C)?];
    ensure!(mass > 0.0 && (mass * inverse - 1.0).abs() < 0.001, "the mass of this thing does not fit what is written beside it");

    let mut own = vec![Vec::new(); groups];
    let mut masses = vec![0f32; groups];
    for piece in 0..pieces {
        let at = piece_list + piece * PIECE;
        let [group, number] = file.get::<[u16; 2]>(at + 0x48)?;
        // a piece without a number is not used
        if number == NONE { continue; }
        let (weight, group) = (finite([file.get::<f32>(at + 0x2C)?])?[0], usize::from(group));
        *masses.get_mut(group).context("a piece of a group that is not there")? += weight;
        own[group].push(json!({ "piece": piece, "mass": weight, "place": finite(file.get::<[f32; 3]>(at + 0x10)?)?, "turn": finite(file.get::<[f32; 4]>(at)?)? }));
    }
    let mut names = Vec::with_capacity(groups);
    for group in 0..groups { names.push(named(file.get(group_list + group * GROUP + 8)?, words)); }
    let list = own.into_iter().zip(masses).enumerate().map(|(group, (pieces, mass))| {
        let at = group_list + group * GROUP;
        let flags = file.get::<[u32; 2]>(at)?;
        let [bone, _, _, parent] = file.get::<[u16; 4]>(at + 0x10)?;
        let numbers: Vec<f32> = file.list::<u16>(at + 0x28, 36)?.into_iter().map(half).collect();
        let mut about = json!({
            "name": names[group], "bone": bone, "hangs_on": names.get(usize::from(parent)).filter(|_| parent != NONE), "mass": mass,
            // a group with less than nothing never breaks off
            "breaks": numbers[0] >= 0.0, "is": FLAGS.iter().filter(|(bit, _)| flags[0] >> bit & 1 == 1).map(|flag| flag.1).collect::<Vec<_>>(),
            "flags": flags.map(|word| format!("{word:08x}")), "numbers": numbers, "pieces": pieces,
        });
        for (number, called) in NUMBERS { about[called] = numbers[number].into(); }
        Ok(about)
    }).collect::<Result<Vec<Value>>>()?;
    let [falls, speed, turning, floats] = file.get::<[f32; 4]>(body + 0x60)?;
    let limits = file.pointer(0x18)?.map(|drawable| joints(&file, drawable, words)).transpose()?.unwrap_or_default();
    Ok(Some(json!({
        "mass": mass, "middle_of_mass": finite(file.get::<[f32; 3]>(0x60)?)?, "inertia": finite(file.get::<[f32; 3]>(body + 0x40)?)?,
        "gravity": falls, "highest_speed": speed, "highest_turning_speed": turning, "floats": floats, "groups": list, "joints": limits,
    })))
}

/// Files for tests, of other crates too.
#[cfg(any(test, feature = "testing"))]
pub mod making {
    use nyxara_core::resource::{making::{floats, Put}, to_half};
    use nyxara_formats::models::breaking::{GROUP, NONE, PIECE};

    /// A lamp of two groups: its foot, and a head of glass that comes off.
    pub fn lamp() -> Vec<u8> {
        let (body, drawable, groups, pieces, joints, limits) = (0x100, 0x200, 0x300, 0x400, 0x500, 0x580);
        let mut file = vec![0; 0x600];
        for (at, to) in [(0x10, body), (0x18, drawable), (0x20, groups), (0x28, pieces), (drawable + 0x90, joints), (joints + 0x30, limits)] { file.put_address(at, to); }
        file.put(0x34, [2, 0, 3, 0]);
        file.put(0x60, floats(&[0.0, 0.0, 1.5]));
        file.put(body + 0x40, floats(&[1.0, 2.0, 3.0, 50.0]));
        file.put(body + 0x5C, floats(&[0.02, 1.0, 150.0, 6.0, 1.25]));
        for (group, flags, name, parent, strength) in [(0, 0u32, 0x11u32, NONE, -1.0), (1, 0b11, 0x22, 0, 100.0)] {
            let at = groups + group * GROUP;
            file.put(at, flags.to_le_bytes());
            file.put(at + 8, name.to_le_bytes());
            file.put(at + 0x10, [group as u8, 0]);
            file.put(at + 0x16, parent.to_le_bytes());
            file.put(at + 0x28, to_half(strength).to_le_bytes());
        }
        for (piece, group, number, mass) in [(0, 0u16, 0u16, 45.0), (1, 1, 1, 5.0), (2, 1, NONE, 9.0)] {
            let at = pieces + piece * PIECE;
            file.put(at, floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 4.0 * piece as f32]));
            file.put(at + 0x2C, floats(&[mass]));
            file.put(at + 0x48, [group.to_le_bytes(), number.to_le_bytes()].concat());
        }
        file.put(joints + 0x28, [1, 0]);
        file.put(limits, floats(&[-0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0]));
        file.put(limits + 0x20, 0x22u32.to_le_bytes());
        file
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::{floats, Put};
    use nyxara_formats::models::breaking::*;
    use nyxara_formats::models::breaking::making::lamp;

    #[test]
    fn groups_with_their_pieces() {
        let file = lamp();
        let words = |hash: u32| (hash == 0x11).then(|| "foot".to_string());
        let made = read(&file, file.len(), &words).unwrap().unwrap();
        assert_eq!((&made["mass"], &made["floats"], &made["middle_of_mass"]), (&json!(50.0), &json!(1.25), &json!([0.0, 0.0, 1.5])));
        let [foot, head] = [&made["groups"][0], &made["groups"][1]];
        assert_eq!((&foot["name"], &foot["breaks"], &foot["hangs_on"], &foot["mass"]), (&json!("foot"), &json!(false), &Value::Null, &json!(45.0)));
        // the third piece is not used, so its mass does not count
        assert_eq!((&head["hangs_on"], &head["breaks_at"], &head["mass"], &head["is"]), (&json!("foot"), &json!(100.0), &json!(5.0), &json!(["breaks_when_hurt", "glass"])));
        assert_eq!((head["pieces"].as_array().unwrap().len(), &head["pieces"][0]["place"]), (1, &json!([0.0, 0.0, 4.0])));
        assert_eq!(made["joints"], json!({ "0x00000022": { "turn": { "least": [-0.5, 0.0, 0.0], "most": [0.5, 0.0, 0.0] } } }));
    }

    #[test]
    fn what_is_broken_itself() {
        let mut file = lamp();
        file.put(0x34, [0, 0]);
        assert!(read(&file, file.len(), &|_| None).unwrap().is_none(), "no groups");
        let mut file = lamp();
        file.put(0x100 + 0x5C, floats(&[1.0]));
        assert!(read(&file, file.len(), &|_| None).is_err(), "the masses disagree");
        let file = lamp();
        for length in 0..0x5B4 { let _ = read(&file[..length], length, &|_| None); }
    }
}
