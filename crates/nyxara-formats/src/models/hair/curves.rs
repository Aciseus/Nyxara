//! Hair as lines, for programs that draw hair themselves: Blender's hair curves, Unreal's grooms, Houdini, Maya.
//!
//! As glTF each part of the hair is a mesh of lines. Its points have the usual attributes and `_WIDTH` (metres), `_ROOT_UV` (where
//! the root is on the picture of the skin), `_CLUMP` (the number of the bundle, 0 for none) and `_VARIANT` (which of the four
//! colours of its dye). `extras` say how many points each hair has, one after the other.
//!
//! As Alembic (`alembic.rs`) each part is an object with curves, in centimetres, with the names that Unreal's importer knows:
//! `groom_width`, `groom_root_uv`, `groom_color`, `groom_clumpid`, `groom_id`, `groom_group_name`, and `groom_guide` for the lines between
//! which the game grows the others.

use nyxara_core::error::{ensure, Result};
use nyxara_formats::alembic::{Archive, Curves};
use nyxara_formats::model::{self, Bone};
use nyxara_formats::models::hair::Grown;
use std::collections::HashMap;

/// What the hair is called where all of it is of one sort: `beard`, `brows`, `lashes`, `fur` or `hair`.
pub fn sort(name: &str) -> &'static str {
    let sorts = [("lashes", "lashes"), ("brows", "brows"), ("beard", "beard"), ("mustache", "beard"), ("stubble", "beard"), ("_fur_", "fur")];
    sorts.iter().find(|sort| name.contains(sort.0)).map_or("hair", |sort| sort.1)
}

/// The hair as glTF, on the bones of the character if there are any.
pub fn gltf(name: &str, parts: &[Grown], bones: &[Bone]) -> Result<Vec<u8>> {
    ensure!(parts.iter().any(|part| !part.hairs.is_empty()), "nothing grows here");
    model::lines(name, parts, bones)
}

/// The hair as Alembic.
pub fn alembic(name: &str, parts: &[Grown]) -> Result<Vec<u8>> {
    ensure!(parts.iter().any(|part| !part.hairs.is_empty()), "nothing grows here");
    // its x is to the right, its y up and its z to the viewer, like in glTF, and it counts in centimetres
    let turned = |p: &[f32; 3]| [100.0 * p[0], 100.0 * p[2], -100.0 * p[1]];
    let mut objects = Vec::new();
    let mut taken: HashMap<String, usize> = HashMap::new();
    for (group, part) in parts.iter().enumerate() {
        let again = taken.entry(part.name.clone()).or_default();
        *again += 1;
        let own = if *again > 1 { format!("{}_{again}", part.name) } else { part.name.clone() };
        let mut hairs = Curves { name: own.clone(), group: group as i32, sort: sort(&part.name).into(), ..Default::default() };
        for hair in &part.hairs {
            hairs.counts.push(hair.line.len() as i32);
            hairs.points.extend(hair.line.iter().map(turned));
            hairs.widths.extend(hair.widths.iter().map(|width| 100.0 * width));
            hairs.colours.extend(&hair.colours);
            // the lowest line of a picture is 0 there
            hairs.roots.push([hair.uv[0], 1.0 - hair.uv[1]]);
            hairs.clumps.push(hair.bundle as i32);
        }
        objects.push(hairs);
        if !part.guides.is_empty() {
            let counts = part.guides.iter().map(|guide| guide.len() as i32).collect();
            objects.push(Curves { name: format!("{own}_guides"), group: group as i32, sort: sort(&part.name).into(), guide: true, counts, points: part.guides.iter().flatten().map(turned).collect(), ..Default::default() });
        }
    }
    Ok(Archive::new(name).write(&objects))
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::hair::curves::*;
    use nyxara_formats::models::hair::Hair;

    fn part() -> Grown {
        let hair = |x: f32| Hair { line: vec![[x, 0.2, 1.0], [x, 0.2, 1.1], [x, 0.3, 1.2]], colours: vec![[0.5, 0.25, 0.125]; 3], widths: vec![0.0004, 0.0003, 0.0001], uv: [x, 0.25], which: 2, bundle: 7, follows: Some(([1, 0, 0, 0, 0, 0, 0, 0], [255, 0, 0, 0, 0, 0, 0, 0])) };
        Grown { name: "hairbob_fr1".into(), hairs: vec![hair(0.1), hair(0.3)], guides: vec![vec![[0.0; 3], [0.0, 0.0, 0.1]]], middle: [0.0; 3] }
    }

    #[test]
    fn lines_with_all_that_is_known_of_them() {
        let bone = |name: &str, parent| Bone { hash: nyxara_core::hash::joaat(name), name: name.into(), parent, under: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], inverse_bind: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0] };
        let file = gltf("cs_x", &[part()], &[bone("root", None), bone("head", Some(0))]).unwrap();
        let (json, data) = model::gltf::parts(&file);
        let one = &json["meshes"][0]["primitives"][0];
        assert_eq!((one["mode"].as_u64(), json["accessors"][one["indices"].as_u64().unwrap() as usize]["count"].as_u64()), (Some(1), Some(8)), "two hairs with two pieces each");
        for name in ["POSITION", "COLOR_0", "_WIDTH", "_ROOT_UV", "_CLUMP", "_VARIANT", "JOINTS_0", "WEIGHTS_0"] {
            let accessor = &json["accessors"][one["attributes"][name].as_u64().unwrap_or_else(|| panic!("{name}")) as usize];
            assert_eq!(accessor["count"], 6, "{name}");
        }
        assert_eq!(json["meshes"][0]["extras"], serde_json::json!({ "hairs": 2, "points_per_hair": [3, 3], "sort": "hair" }));
        let widths = &json["accessors"][one["attributes"]["_WIDTH"].as_u64().unwrap() as usize];
        let at = json["bufferViews"][widths["bufferView"].as_u64().unwrap() as usize]["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(f32::from_le_bytes(data[at + 8..at + 12].try_into().unwrap()), 0.0001);
        assert_eq!(json["nodes"].as_array().unwrap().iter().filter(|node| node["skin"] == 0).count(), 1);
        assert!(gltf("x", &[], &[]).is_err() && alembic("x", &[]).is_err());
    }

    #[test]
    fn sorts_of_hair() {
        assert_eq!(["crm_dog_fur_body_long_00", "eyelashes_x", "eyebrows_x", "beardfull_mr1", "hairbob"].map(sort), ["fur", "lashes", "brows", "beard", "hair"]);
    }

    #[test]
    fn alembic_has_centimetres_with_y_up() {
        let file = alembic("cs_x", &[part(), part()]).unwrap();
        assert_eq!(&file[..5], b"Ogawa");
        let has = |bytes: &[u8]| file.windows(bytes.len()).any(|part| part == bytes);
        assert!(has(b"hairbob_fr1_guides") && has(b"hairbob_fr1_2") && has(b"groom_root_uv"));
        let point: Vec<u8> = [10.0f32, 100.0, -20.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert!(has(&point), "the first point, turned");
    }
}
