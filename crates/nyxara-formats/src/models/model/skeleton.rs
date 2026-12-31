//! The bones of a drawable. A skeleton has a list of bones with 80 bytes each and a list of matrices, in the same order.
//!
//! What people wear has bones of its own around those of the body, so that cloth lies over a joint and does not go through
//! it. Each names the bone of the body that it belongs to. They can be in several skeletons, such as one for the chest and
//! one for the arms: the drawable has one of them, and a list of the others.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Resource;
use nyxara_formats::models::model::{Bone, Drawable, Geometry};

const BONE: usize = 0x50;
/// More skeletons than any drawable has beside its first; the most in the game's files are seven.
const MOST_OTHERS: usize = 64;

/// The bones of the drawable at `at`, none if it has no skeleton.
pub fn read(file: &Resource, at: usize) -> Result<Vec<Bone>> {
    let mut bones = file.near(at + 0x18).map_or(Ok(Vec::new()), |skeleton| one(file, skeleton))?;
    for skeleton in others(file, at) {
        let before = bones.len();
        // only bones of clothes come this way, so all of them name one of the body
        let Some(more) = one(file, skeleton).ok().filter(|more| more.iter().all(|bone| bone.under != 0)) else { continue };
        bones.extend(more.into_iter().map(|bone| Bone { parent: bone.parent.map(|parent| before + parent), ..bone }));
    }
    Ok(bones)
}

/// Where the other skeletons of a drawable are.
fn others(file: &Resource, at: usize) -> Vec<usize> {
    let count = file.get::<u16>(at + 0x9C).unwrap_or(0) as usize;
    let list = file.near(at + 0xA0).filter(|_| count <= MOST_OTHERS);
    list.and_then(|list| (0..count).map(|number| file.near(list + 8 * number)).collect()).unwrap_or_default()
}

fn one(file: &Resource, skeleton: usize) -> Result<Vec<Bone>> {
    let bones = file.near(skeleton + 0x28).context("it has no bones")?;
    let matrices = file.near(skeleton + 0x30).context("it has no matrices")?;
    (0..file.get::<u16>(skeleton + 0x6C)? as usize).map(|number| {
        let bone = bones + BONE * number;
        let parent = file.get::<i16>(bone + 0x46)?;
        ensure!(i32::from(parent) < number as i32, "bone {number} comes before its parent {parent}");
        let name = file.near(bone + 0x30).map_or(&[][..], |name| &file.bytes[name..file.first]);
        Ok(Bone {
            name: String::from_utf8_lossy(name.split(|byte| *byte == 0).next().unwrap_or(name)).into_owned(),
            hash: file.get(bone + 0x1C)?,
            parent: usize::try_from(parent).ok(),
            under: file.get(bone + 0x2C)?,
            translation: file.get(bone + 0x10)?,
            rotation: file.get(bone)?,
            scale: file.get(bone + 0x20)?,
            inverse_bind: file.get(matrices + 64 * number)?,
        })
    }).collect()
}

/// Turns the bone numbers of a geometry into places in `bones`.
///
/// Mostly they are that already. Parts of people have no skeleton of their own: there, the model has a list of hashes, and
/// a number is a place in it. A bone that is not known yet is added without a place of its own; `join` finds it one.
pub fn attach(file: &Resource, model: usize, bones: &mut Vec<Bone>, geometry: &mut Geometry) -> Result<()> {
    // of the three bits, the first says that there is a list, the others that it is one of something else
    let has_list = file.get::<u8>(model + 0x31)? & 0b11_0100 == 0b00_0100;
    let list = file.near(model + 0x28).filter(|_| has_list);
    if list.is_none() && bones.is_empty() {
        geometry.joints.clear();
        geometry.weights.clear();
        return Ok(());
    }
    let count = if list.is_some() { file.get::<u16>(model + 0x14)? as usize } else { bones.len() };
    let mut places: Vec<Option<u16>> = if list.is_some() { vec![None; count] } else { Vec::new() };
    let followed = geometry.joints.iter_mut().flatten().zip(geometry.weights.iter().flatten()).filter(|(_, weight)| **weight != 0);
    for (joint, _) in followed {
        let number = *joint as usize;
        ensure!(number < count, "a vertex follows bone {number}, and there are {count}");
        let Some(list) = list else { continue };
        *joint = match places[number] {
            Some(place) => place,
            None => {
                let hash = file.get(list + 4 * number)?;
                let place = bones.iter().position(|bone| bone.hash == hash).unwrap_or_else(|| {
                    bones.push(Bone::unknown(hash));
                    bones.len() - 1
                });
                *places[number].insert(place.try_into().context("too many bones")?)
            }
        };
    }
    Ok(())
}

/// The bone that all shapes of a model hang on, if they do not bend: a model says at +0x31 whether they do, and at +0x33 which
/// bone it is.
pub fn holder(file: &Resource, model: usize, bones: &[Bone]) -> Option<u16> {
    let [flags, _, bone] = file.get::<[u8; 3]>(model + 0x31).ok()?;
    (flags & 1 == 0 && usize::from(bone) < bones.len()).then_some(bone.into())
}

/// Puts each shape that hangs on a bone where this bone is, and lets it follow the bone. A file that goes back into the game
/// is made without this, because there the places of such a shape count from its bone.
pub fn hang(drawables: &mut [Drawable]) {
    for Drawable { bones, geometries, .. } in drawables {
        for shape in geometries {
            let Some((holder, bone)) = shape.holder.take().and_then(|holder| Some((holder, bones.get(usize::from(holder))?))) else { continue };
            // the way back from the bone: the matrix the other way round
            let [x, y, z, place]: [[f32; 3]; 4] = std::array::from_fn(|column| std::array::from_fn(|row| bone.inverse_bind[4 * column + row]));
            let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let size = dot(x, cross(y, z));
            if size.abs() < 1e-9 { continue; }
            let rows = [cross(y, z), cross(z, x), cross(x, y)].map(|row| row.map(|number| number / size));
            for at in &mut shape.positions {
                let from: [f32; 3] = std::array::from_fn(|axis| at[axis] - place[axis]);
                *at = rows.map(|row| dot(row, from));
            }
            for normal in &mut shape.normals {
                let turned = rows.map(|row| dot(row, *normal));
                let length = dot(turned, turned).sqrt();
                if length > 0.0 { *normal = turned.map(|number| number / length); }
            }
            shape.joints = vec![[holder, 0, 0, 0, 0, 0, 0, 0]; shape.positions.len()];
            shape.weights = vec![[255, 0, 0, 0, 0, 0, 0, 0]; shape.positions.len()];
        }
    }
}
