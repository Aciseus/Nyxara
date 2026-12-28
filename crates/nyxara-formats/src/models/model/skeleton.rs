//! The bones of a drawable. A skeleton has a list of bones with 80 bytes each and a list of matrices, in the same order.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Resource;
use nyxara_formats::models::model::{Bone, Geometry};

const BONE: usize = 0x50;

/// The bones of the drawable at `at`, none if it has no skeleton.
pub fn read(file: &Resource, at: usize) -> Result<Vec<Bone>> {
    let Some(skeleton) = file.near(at + 0x18) else { return Ok(Vec::new()) };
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
