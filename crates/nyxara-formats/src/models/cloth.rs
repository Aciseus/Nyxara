//! Cloth that moves by itself: flags, awnings, skirts and coats. The game moves its points and keeps them together with springs.
//!
//! A file of cloth has 2 at +0x1A and 0 or the mark of clothes at +0x1C. It has two levels of detail of 0x2A0 bytes each, from +0x20 on:
//!
//! - +8: address and number (u16) of its points: x, y, z and one divided by the mass; 0 for a point that never moves
//! - +0x18: the same for its springs: two points (u16), length, strength, flags. Some are only there to fill up a row: both points are 0
//! - +0x120: the mass of all
//! - +0x200: address of the bones each point follows: eight hashes and eight weights
//! - +0x230: number of its maps, and their address: 24 bytes each, the name (+0), the number of points (+8), the address of a byte for each
//! - +0x240: number of corners, and their address: u16, four for each face

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Resource;
use nyxara_formats::pso::named;
use nyxara_formats::shapes::Part;
use serde_json::{json, Map, Value};

const KIND: (usize, u8) = (0x1A, 2);
const MARK: usize = 0x1C;
const CLOTHES: u32 = 0x7D8F_3DB3;
const LEVELS: [usize; 2] = [0x20, 0x2C0];
const LEVEL: usize = 0x2A0;
/// More of anything than this is no cloth.
const MOST: usize = 1 << 16;

pub struct Spring {
    pub ends: [u16; 2],
    pub length: f32,
    pub strength: f32,
}

#[derive(Default)]
pub struct Level {
    pub points: Vec<[f32; 3]>,
    /// In kilograms; None for a point that stays where it is.
    pub masses: Vec<Option<f32>>,
    pub springs: Vec<Spring>,
    pub mass: f32,
    pub faces: Vec<[u16; 4]>,
    /// For each point the bones that it follows, with how much each of them counts.
    pub follows: Vec<Vec<(u32, u8)>>,
    pub maps: Vec<(u32, Vec<u8>)>,
}

pub struct Cloth {
    pub is_worn: bool,
    pub levels: Vec<Level>,
}

pub fn is_one(bytes: &[u8]) -> bool {
    bytes.get(KIND.0) == Some(&KIND.1) && bytes.len() >= LEVELS[1] && nyxara_core::resource::value::<u32>(bytes, MARK).is_some_and(|mark| mark == 0 || mark == CLOTHES)
}

fn level(file: &Resource, at: usize) -> Result<Option<Level>> {
    let count = usize::from(file.get::<u16>(at + 0x10)?);
    let Some(points) = file.pointer(at + 8)?.filter(|_| count > 0) else { return Ok(None) };
    file.part(at, LEVEL)?;
    let points: Vec<[f32; 4]> = file.list(points, count)?;
    ensure!(points.iter().flatten().all(|number| number.is_finite() && number.abs() < 10_000.0), "a point of the cloth is nowhere");
    let inside = |corner: &u16| usize::from(*corner) < count;

    let springs = match (file.get::<u16>(at + 0x20)?, file.pointer(at + 0x18)?) {
        (number @ 1.., Some(list)) => (0..usize::from(number)).map(|number| {
            let at = list + number * 16;
            Ok(Spring { ends: file.get(at)?, length: file.get(at + 4)?, strength: file.get(at + 8)? })
        }).collect::<Result<Vec<_>>>()?,
        _ => Vec::new(),
    };
    ensure!(springs.iter().all(|spring| spring.ends.iter().all(inside)), "a spring of the cloth holds no point");

    let corners = file.get::<u32>(at + 0x240)? as usize;
    let faces = match file.pointer(at + 0x248)? {
        Some(list) if corners <= MOST * 4 => file.list::<[u16; 4]>(list, corners / 4)?,
        _ => Vec::new(),
    };
    ensure!(faces.iter().flatten().all(inside), "a face of the cloth has no such corner");

    let follows = match file.pointer(at + 0x200)? {
        Some(list) => (0..count).map(|point| {
            let (bones, weights) = (file.get::<[u32; 8]>(list + point * 40)?, file.get::<[u8; 8]>(list + point * 40 + 32)?);
            Ok(bones.into_iter().zip(weights).filter(|(bone, weight)| *bone != 0 && *weight > 0).collect())
        }).collect::<Result<Vec<_>>>()?,
        None => Vec::new(),
    };

    let mut maps = Vec::new();
    if let Some(list) = file.pointer(at + 0x238)? {
        for map in 0..(file.get::<u32>(at + 0x230)? as usize).min(64) {
            let at = list + map * 24;
            if file.get::<u32>(at + 8)? as usize != count { continue; }
            maps.push((file.get(at)?, file.part(file.target(at + 16)?, count)?.to_vec()));
        }
    }
    Ok(Some(Level {
        masses: points.iter().map(|point| (point[3] > 0.0).then(|| 1.0 / point[3])).collect(),
        points: points.into_iter().map(|[x, y, z, _]| [x, y, z]).collect(),
        springs: springs.into_iter().filter(|spring| spring.ends != [0, 0]).collect(),
        mass: Some(file.get::<f32>(at + 0x120)?).filter(|mass| mass.is_finite()).unwrap_or(0.0),
        faces, follows, maps,
    }))
}

pub fn read(bytes: &[u8], first: usize) -> Result<Cloth> {
    ensure!(is_one(bytes), "this is no cloth");
    let file = Resource::new(bytes, first);
    let best = level(&file, LEVELS[0])?.context("this cloth has no points")?;
    // the one for far away is often missing
    let far = level(&file, LEVELS[1]).ok().flatten();
    Ok(Cloth { is_worn: file.get::<u32>(MARK)? == CLOTHES, levels: std::iter::once(best).chain(far).collect() })
}

impl Cloth {
    pub fn json(&self, words: &dyn Fn(u32) -> Option<String>) -> Value {
        let levels = self.levels.iter().map(|level| json!({
            "mass": level.mass, "points": level.points, "masses": level.masses, "faces": level.faces,
            "springs": level.springs.iter().map(|spring| json!([spring.ends[0], spring.ends[1], spring.length, spring.strength])).collect::<Vec<_>>(),
            "maps": level.maps.iter().map(|(name, values)| (named(*name, words), json!(values))).collect::<Map<_, _>>(),
            "bones": level.follows.iter().map(|bones| bones.iter().map(|(bone, weight)| (named(*bone, words), Value::from(*weight))).collect::<Map<_, _>>()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>();
        json!({ "worn": self.is_worn, "springs_are": ["point", "point", "length", "strength"], "levels": levels })
    }

    /// The best level as a shape; None if it has no faces.
    pub fn part(&self, name: &str) -> Option<Part> {
        let level = self.levels.first()?;
        let halves = level.faces.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).filter(|[a, b, c]| a != b && b != c && a != c);
        let indices: Vec<u32> = halves.flatten().map(u32::from).collect();
        (!indices.is_empty()).then(|| Part { name: name.into(), colour: nyxara_formats::shapes::palette(4), indices, positions: level.points.clone() })
    }
}

/// Files for tests, of other crates too.
#[cfg(any(test, feature = "testing"))]
pub mod making {
    use nyxara_core::resource::making::{floats, Put};
    use nyxara_formats::models::cloth::{KIND, LEVELS};

    /// A flag of four points, two of which are nailed to its pole.
    pub fn flag() -> Vec<u8> {
        let (points, springs, faces, bones, maps, map) = (0x600, 0x640, 0x680, 0x690, 0x740, 0x760);
        let mut file = vec![0; 0x770];
        file[KIND.0] = KIND.1;
        let at = LEVELS[0];
        for (from, to) in [(at + 8, points), (at + 0x18, springs), (at + 0x248, faces), (at + 0x200, bones), (at + 0x238, maps), (maps + 16, map)] { file.put_address(from, to); }
        for (from, count) in [(at + 0x10, 4), (at + 0x20, 3), (at + 0x230, 1), (at + 0x240, 8), (maps, 0x77), (maps + 8, 4)] { file[from] = count; }
        file.put(at + 0x120, floats(&[1.0]));
        for (point, place) in [[0.0, 0.0, 2.0, 0.0], [0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 1.0, 2.0], [1.0, 0.0, 2.0, 2.0]].iter().enumerate() { file.put(points + 16 * point, floats(place)); }
        for (spring, ends) in [[0, 0, 3, 0], [1, 0, 2, 0], [0, 0, 0, 0]].iter().enumerate() {
            file.put(springs + 16 * spring, ends);
            if spring < 2 { file.put(springs + 16 * spring + 4, floats(&[1.0, 0.5])); }
        }
        // one face of four corners and one of three
        file.put(faces, [0, 0, 1, 0, 2, 0, 3, 0, 0, 0, 1, 0, 2, 0, 2, 0]);
        file.put(bones, 0x99u32.to_le_bytes());
        file[bones + 32] = 255;
        file.put(map, [255, 255, 0, 0]);
        file
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::cloth::*;
    use nyxara_formats::models::cloth::making::flag;

    #[test]
    fn a_flag_on_its_pole() {
        let file = flag();
        assert!(is_one(&file) && !is_one(&file[..0x20]) && !is_one(&vec![0; 0x600]));
        let cloth = read(&file, file.len()).unwrap();
        let level = &cloth.levels[0];
        assert_eq!((cloth.is_worn, cloth.levels.len(), level.points[2], &level.masses[..]), (false, 1, [1.0, 0.0, 1.0], &[None, None, Some(0.5), Some(0.5)][..]));
        assert_eq!((level.springs.len(), level.springs[1].ends, &level.follows[0][..], level.follows[1].len()), (2, [1, 2], &[(0x99, 255)][..], 0), "the last spring only fills the row");
        assert_eq!(cloth.part("flag").unwrap().indices, [0, 1, 2, 0, 2, 3, 0, 1, 2]);
        let made = cloth.json(&|hash| (hash == 0x77).then(|| "pinned".into()));
        assert_eq!((&made["levels"][0]["maps"]["pinned"], &made["levels"][0]["springs"][0]), (&json!([255, 255, 0, 0]), &json!([0, 3, 1.0, 0.5])));
    }

    #[test]
    fn a_torn_flag() {
        let mut file = flag();
        file[0x680] = 9;
        assert!(read(&file, file.len()).is_err(), "a corner that is not there");
        let file = flag();
        for length in 0..file.len() { let _ = read(&file[..length], length); }
    }
}
