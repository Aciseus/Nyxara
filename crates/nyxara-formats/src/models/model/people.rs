//! People are made of parts, each in a file of its own: head, hands, hair, clothes. The parts name the bones they follow, and
//! the skeleton is in yet another file; clothes have more bones, which hang on those. Skin has no colour in its file either.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::hash::name64;
use nyxara_core::resource::value;
use nyxara_formats::models::model::{Bone, Drawable};
use std::collections::HashMap;

/// The top bone of the face, and the bone of the head that it belongs to. No part says so, but in the few files that have
/// both it is this way.
pub const FACE_ROOT: (u32, u32) = (0x5453_2D85, 0x34C5_3E77);

/// Puts the parts on one skeleton, `bones`. The first drawable of the result has the bones and no shape; the parts after it
/// have shapes and no bones, and follow those of the first.
pub fn join(mut bones: Vec<Bone>, mut parts: Vec<Drawable>) -> Result<Vec<Drawable>> {
    let body = bones.len();
    let mut place_of = HashMap::new();
    for (place, bone) in bones.iter().enumerate() {
        place_of.entry(bone.hash).or_insert(place);
    }
    for part in &mut parts {
        let mut places: Vec<usize> = Vec::new();
        for mut bone in std::mem::take(&mut part.bones) {
            // parents come first, so theirs is known
            bone.parent = bone.parent.and_then(|parent| places.get(parent).copied());
            if let Some(&under) = place_of.get(&bone.under).filter(|place| bone.under != 0 && **place < body) {
                bone.parent.get_or_insert(under);
                bone.inverse_bind = after(&bone.inverse_bind, &bones[under].inverse_bind);
            }
            let place = *place_of.entry(bone.hash).or_insert(bones.len());
            places.push(place);
            if place == bones.len() {
                bones.push(bone);
                continue;
            }
            // another part may have named this bone without having it; but no bone can be above its own parent
            let only_named = place >= body && bones[place].name.is_empty() && !bone.name.is_empty();
            if only_named && !bone.parent.is_some_and(|parent| belongs(&bones, parent, place)) {
                bones[place] = bone;
            }
        }
        for geometry in &mut part.geometries {
            for (joint, weight) in geometry.joints.iter_mut().flatten().zip(geometry.weights.iter().flatten()) {
                if *weight != 0 {
                    let place = *places.get(*joint as usize).with_context(|| format!("a part follows its bone {joint} and has {}", places.len()))?;
                    *joint = place.try_into().context("too many bones")?;
                }
            }
        }
    }
    ensure!(bones.len() <= 1 << 16, "too many bones");
    // the face first: until it is on the head its bones are said to be around the hips
    hang_face(&mut bones, body);
    if body > 0 {
        tie_loose_ends(&bones, &mut parts);
    }
    parts.insert(0, Drawable { bones, ..Default::default() });
    Ok(parts)
}

/// Whether the bone at `place` is `top` or hangs on it, however far below.
fn belongs(bones: &[Bone], place: usize, top: usize) -> bool {
    // more steps than there are bones would be a circle
    let mut up = std::iter::successors(Some(place), |place| bones[*place].parent).take(bones.len() + 1);
    up.any(|place| place == top)
}

/// The face counts from the head and not from the ground, so it needs the head's matrix as well.
fn hang_face(bones: &mut [Bone], body: usize) {
    let face = bones.iter().position(|bone| bone.hash == FACE_ROOT.0 && bone.parent.is_none());
    let head = bones[..body].iter().position(|bone| bone.hash == FACE_ROOT.1);
    let (Some(face), Some(head)) = (face, head) else { return };
    bones[face].parent = Some(head);
    let to_head = bones[head].inverse_bind;
    let rig: Vec<usize> = (0..bones.len()).filter(|place| belongs(bones, *place, face)).collect();
    for place in rig {
        bones[place].inverse_bind = after(&bones[place].inverse_bind, &to_head);
    }
}

/// The matrix that does `first` and then `second`. The fourth rows are not looked at: they would be 0, 0, 0, 1.
fn after(second: &[f32; 16], first: &[f32; 16]) -> [f32; 16] {
    let mut both = *second;
    for column in 0..4 {
        for row in 0..3 {
            let turned: f32 = (0..3).map(|step| second[4 * step + row] * first[4 * column + step]).sum();
            both[4 * column + row] = turned + if column == 3 { second[12 + row] } else { 0.0 };
        }
    }
    both
}

/// Where a bone is in the model, from the matrix that leads the other way.
fn middle(bone: &Bone) -> [f32; 3] {
    let matrix = &bone.inverse_bind;
    std::array::from_fn(|axis| -(0..3).map(|row| matrix[4 * axis + row] * matrix[12 + row]).sum::<f32>())
}

/// A bone that hangs on nothing stays where it is while the body moves, and what follows it is pulled long, such as the
/// toes of shoes. What follows such a bone follows the nearest one of the body instead.
fn tie_loose_ends(bones: &[Bone], parts: &mut [Drawable]) {
    let face = bones.iter().position(|bone| bone.hash == FACE_ROOT.0);
    let tied = |place: &usize| belongs(bones, *place, 0) || face.is_some_and(|face| belongs(bones, *place, face));
    let (tied, loose): (Vec<usize>, Vec<usize>) = (0..bones.len()).partition(tied);
    let tied: Vec<(usize, [f32; 3])> = tied.into_iter().map(|place| (place, middle(&bones[place]))).collect();
    if loose.is_empty() {
        return;
    }
    for part in parts {
        // the middle of all that follows a loose bone, by how much it does
        let mut followers: HashMap<u16, ([f32; 3], f32)> = HashMap::new();
        for geometry in &part.geometries {
            for ((position, joints), weights) in geometry.positions.iter().zip(&geometry.joints).zip(&geometry.weights) {
                for (joint, weight) in joints.iter().zip(weights) {
                    if *weight != 0 && loose.binary_search(&(*joint as usize)).is_ok() {
                        let (sum, count) = followers.entry(*joint).or_default();
                        let weight = f32::from(*weight);
                        *sum = std::array::from_fn(|axis| sum[axis] + position[axis] * weight);
                        *count += weight;
                    }
                }
            }
        }
        let nearest = |(joint, (sum, count)): (u16, ([f32; 3], f32))| {
            let way = |bone: &[f32; 3]| (0..3).map(|axis| (sum[axis] / count - bone[axis]).powi(2)).sum::<f32>();
            let bone = tied.iter().min_by(|a, b| way(&a.1).total_cmp(&way(&b.1)))?;
            Some((joint, bone.0 as u16))
        };
        let instead: HashMap<u16, u16> = followers.into_iter().filter_map(nearest).collect();
        if instead.is_empty() {
            continue;
        }
        for joint in part.geometries.iter_mut().flat_map(|geometry| &mut geometry.joints).flatten() {
            *joint = instead.get(joint).copied().unwrap_or(*joint);
        }
    }
}

/// A part's file name without its ending and without the mark for a finer or a coarser one.
pub fn part_stem(name: &str) -> &str {
    let file = name.rsplit('/').next().unwrap_or(name);
    let stem = file.rfind('.').map_or(file, |dot| &file[..dot]);
    ["+hi", "+lo"].iter().find_map(|mark| stem.strip_suffix(mark)).unwrap_or(stem)
}

/// Whether a file has this hash anywhere it can have one.
fn mentions(bytes: &[u8], hash: u64) -> bool {
    bytes.chunks_exact(8).any(|word| word == hash.to_le_bytes())
}

/// The colours of a part whose shaders name none, by the names that the game's artists give: all textures of a set are
/// called like the part, but for the last word of its name. This is only a guess, so another texture of the set has to be
/// in the part's file.
pub fn part_albedo(name: &str, bytes: &[u8]) -> Option<u64> {
    let stem = part_stem(name);
    let (mut set, last) = stem.rsplit_once('_')?;
    if last.bytes().all(|digit| digit.is_ascii_digit()) {
        // the last word has a number behind it
        set = set.rsplit_once('_').map_or(set, |(set, _)| set);
    }
    let texture = |what: &str| name64(&format!("{set}_c0_000_{what}"));
    ["nm", "muv_id", "muv_nm"].iter().any(|what| mentions(bytes, texture(what))).then(|| texture("ab"))
}

/// The textures that could be a face, by the head's name, the likeliest first. The heads' files mostly name none, and the
/// kits only have a grey one for them, which the game mixes with others.
pub fn face_albedos(name: &str) -> Vec<u64> {
    let stem = part_stem(name);
    if !stem.contains("head_") {
        return Vec::new();
    }
    let set = stem.strip_suffix("_full").or_else(|| stem.strip_suffix("_cull")).unwrap_or(stem);
    ["c0_000_ab", "c0_001_ab", "c1_000_ab", "c1_001_ab", "000_ab", "ab"].iter().map(|texture| name64(&format!("{set}_{texture}"))).collect()
}

/// The colours that the kits give a part. In the file of the kits, the hash of a part's name is followed by those of its
/// colours and its normals. There are several for a part that comes in several colours; best is the one whose normals the
/// part has itself, and else the first.
pub fn kit_albedo(kits: &[u8], name: &str, bytes: &[u8]) -> Option<u64> {
    let part = name64(part_stem(name)).to_le_bytes();
    let behind = kits.chunks_exact(8).enumerate().filter(|(_, word)| *word == part).filter_map(|(number, _)| value::<[u64; 2]>(kits, 8 * number + 8));
    let textures: Vec<[u64; 2]> = behind.filter(|textures| !textures.contains(&0)).collect();
    textures.iter().find(|[_, normals]| mentions(bytes, *normals)).or(textures.first()).map(|[colours, _]| *colours)
}
