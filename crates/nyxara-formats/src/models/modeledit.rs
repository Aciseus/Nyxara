//! Puts an edited glTF file back into the game's file that it was made from. The game's file stays as it is but for what
//! was changed: where vertices are, where they face, and where in the pictures they are. An unchanged glTF file gives the
//! game's own file again, byte for byte.
//!
//! It has to be the same shape still. Another number of triangles or shapes, another material or another skeleton are
//! refused, and the message says what to do. How vertices follow bones, their colours and the coarser levels of detail
//! stay as they are.
//!
//! Not everything about a meshlet's culling is known: its radius grows with what is moved, but the direction it faces does
//! not follow. A vertex that is moved very far may vanish at some angles.

mod boxes;
mod reader;
mod write;

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_formats::model::gltf::{bone_name, material_name, turned};
use nyxara_formats::model::search::search;
use nyxara_formats::model::vertices::{bounds, Vertices};
use nyxara_formats::model::{self, Drawable, Geometry};
use reader::{Given, Shape};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The numbers of a drawable and of a geometry in it.
type Place = (usize, usize);

/// The file `bytes`, whose first block has the length `first`, with the shapes that `glb` has.
pub fn apply(bytes: &[u8], first: usize, glb: &[u8]) -> Result<Vec<u8>> {
    let drawables = model::drawables(bytes, first)?;
    ensure!(!drawables.is_empty(), "there is no shape in the game's file");
    let given = Given::read(glb)?;
    same_bones(&given, &drawables)?;
    let shapes = pair(given.shapes()?, &drawables)?;

    let file = model::open(bytes, first)?;
    let found = search(&file);
    let mut out = bytes.to_vec();
    let mut changed: boxes::Changed = HashMap::new();
    let mut written = HashSet::new();
    for ((drawable, number), shape) in shapes {
        let old = &drawables[drawable].geometries[number];
        // the geometries of all models are counted through
        let geometries = found[drawable].models.iter().flat_map(|model| model.geometries.iter().enumerate().map(move |(place, geometry)| (model.at, place, &geometry.1)));
        let (model, place, buffers) = geometries.skip(number).next().context("the game's file has fewer geometries than were read")?;
        let vertices = Vertices::read(&file, buffers.vertices)?;
        ensure!(written.insert(vertices.data), "{}: another shape has the same vertices in the game's file, so it cannot be changed", shape.name);
        let moved = put(&mut out, first, &vertices, old, &shape).with_context(|| shape.name.clone())?;
        if moved {
            let now = Vertices::read(&model::open(&out, first)?, buffers.vertices)?.positions(old.positions.len())?;
            boxes::widen(&mut out, &file, buffers.meshlets, &old.positions, &now)?;
            changed.entry(model).or_default().insert(place, bounds(&now));
        }
    }
    boxes::update(&mut out, &file, &found, &changed)?;
    Ok(out)
}

/// Writes what is new in a shape, and tells whether a vertex was moved.
fn put(out: &mut [u8], first: usize, vertices: &Vertices, old: &Geometry, shape: &Shape) -> Result<bool> {
    debug_assert!(first <= out.len());
    let new_of = same_faces(shape, old)?;
    /// Vertices that no triangle has are not in the glTF file: they stay.
    fn sorted<T: Copy>(new_of: &[Option<usize>], new: &[T], old: &[T]) -> Vec<T> {
        new_of.iter().zip(old).map(|(place, old)| place.map_or(*old, |place| new[place])).collect()
    }
    let count = shape.positions.len();
    let moved = write::positions(out, vertices, &old.positions, &sorted(&new_of, &shape.positions, &old.positions))?;
    if shape.normals.len() == count && old.normals.len() == old.positions.len() {
        write::normals(out, vertices, &old.normals, &sorted(&new_of, &shape.normals, &old.normals))?;
    }
    if let Some(old) = old.uvs.as_ref().filter(|_| shape.uvs.len() == count) {
        write::uvs(out, vertices, old, &sorted(&new_of, &shape.uvs, old))?;
    }
    Ok(moved)
}

/// Finds out which geometry of the game's file each shape is.
fn pair(shapes: Vec<Shape>, drawables: &[Drawable]) -> Result<BTreeMap<Place, Shape>> {
    let mut pairs: BTreeMap<Place, Shape> = BTreeMap::new();
    for shape in shapes {
        let name = shape.name.clone();
        let Some(place) = find(&shape, drawables).with_context(|| name.clone())? else { continue };
        let (drawable, number) = place;
        let own = &drawables[drawable];
        let geometry = own.geometries.get(number).with_context(|| format!("{name}: this would be shape {number} of drawable {drawable}, which has {}. Shapes cannot be added", own.geometries.len()))?;
        ensure!(!geometry.positions.is_empty(), "{name}: shape {number} of drawable {drawable} is empty in the game's file");
        let material = material_name(own, drawable, number);
        ensure!(
            shape.material == material,
            "{name}: its material is {} and should be {}. Materials cannot be changed here: give it its old one back, and change its textures as .png files instead",
            shape.material.as_deref().unwrap_or("missing"),
            material.as_deref().unwrap_or("none"),
        );
        if let Some(other) = pairs.insert(place, shape) {
            bail!("{} and {name} are both shape {number} of drawable {drawable}. Shapes cannot be added: delete one of them", other.name);
        }
    }
    for (drawable, own) in drawables.iter().enumerate() {
        for number in (0..own.geometries.len()).filter(|number| !own.geometries[*number].positions.is_empty()) {
            ensure!(pairs.contains_key(&(drawable, number)), "shape {number} of drawable {drawable} is missing. Shapes cannot be deleted: put it back, or move all of its vertices out of sight");
        }
    }
    Ok(pairs)
}

/// The place of one shape; None if it is of another file, such as a vehicle's wheels, which `convert` adds.
fn find(shape: &Shape, drawables: &[Drawable]) -> Result<Option<Place>> {
    if let Some(place) = shape.place {
        return Ok((place.0 < drawables.len()).then_some(place));
    }
    // Blender forgets the place but keeps the material, and no two shapes have the same
    let material = shape.material.as_deref().context("it has no material, so nothing tells which shape of the game this is. Edit the file as it was exported, and keep its materials")?;
    let mut places = drawables.iter().enumerate().flat_map(|(drawable, own)| (0..own.geometries.len()).map(move |number| (drawable, number)));
    let own = places.find(|&(drawable, number)| {
        !drawables[drawable].geometries[number].positions.is_empty() && material_name(&drawables[drawable], drawable, number).as_deref() == Some(material)
    });
    if own.is_some() {
        return Ok(own);
    }
    let drawable = material.strip_prefix("drawable").and_then(|rest| rest.split_once("_shader")?.0.parse::<usize>().ok());
    ensure!(
        drawable.is_some_and(|drawable| drawable >= drawables.len()),
        "the game has no material {material} here (they are called like drawable0_shader1), so this shape is new or its material was changed. Shapes cannot be added, and materials not be changed: give it its old one back",
    );
    Ok(None)
}

/// For each vertex of the game's shape, the one of the glTF file that stands for it.
///
/// Both have the same triangles in the same order, so each corner of one is the same corner of the other. Blender puts the
/// vertices in another order, and doubles those where two faces have different normals or places in the pictures.
fn same_faces(shape: &Shape, old: &Geometry) -> Result<Vec<Option<usize>>> {
    ensure!(
        shape.indices.len() == old.indices.len(),
        "it has {} triangles, and the game's has {}. Vertices can be moved, but no faces added or deleted: in Blender, no extruding, no loop cuts, no merging of vertices",
        shape.indices.len() / 3,
        old.indices.len() / 3,
    );
    let [low, high] = bounds(&old.positions);
    let size = (0..3).map(|axis| high[axis] - low[axis]).fold(0.0, f32::max);
    let near = 1e-4 * size + 1e-6;
    let mut new_of = vec![None; old.positions.len()];
    for (new, old) in shape.indices.iter().zip(&old.indices) {
        let new = *new as usize;
        let known: usize = *new_of[*old as usize].get_or_insert(new);
        let together = shape.positions[known].iter().zip(shape.positions[new]).all(|(a, b)| (a - b).abs() <= near);
        ensure!(together, "its faces are not those of the game's shape, or in another order. Move vertices, but leave the faces as they were exported");
    }
    Ok(new_of)
}

/// Refuses another skeleton: the game would not know its bones. Those of clothes may be missing: Nyxara 1.0.2 left most of them
/// out, and the skeleton is never written.
fn same_bones(given: &Given, drawables: &[Drawable]) -> Result<()> {
    const KEEP: &str = "The skeleton cannot be changed: edit the shape only, and keep the armature as it was exported";
    let own: Vec<&Drawable> = drawables.iter().filter(|drawable| !drawable.bones.is_empty()).collect();
    let skins = given.skins();
    ensure!(skins.len() >= own.len(), "it has {} skeletons, and the game's file {}. {KEEP}", skins.len(), own.len());
    for (drawable, skin) in own.iter().zip(&skins) {
        let (all, of_clothes) = (drawable.bones.len(), drawable.bones.iter().filter(|bone| bone.under != 0).count());
        ensure!((all - of_clothes..=all).contains(&skin.len()), "its skeleton has {} bones, and the game's has {all}. {KEEP}", skin.len());
        let nodes: HashMap<&str, &reader::Joint> = skin.iter().map(|joint| (joint.name, joint)).collect();
        for bone in &drawable.bones {
            let name = bone_name(bone);
            let Some(joint) = nodes.get(name.as_str()) else {
                ensure!(bone.under != 0, "the bone {name} is missing or has another name. {KEEP}");
                continue;
            };
            let [wide, deep, high] = bone.scale;
            let same = |given: [f64; 3], own: [f32; 3]| given.iter().zip(own.map(f64::from)).all(|(given, own)| (given - own).abs() <= 1e-3 * (1.0 + own.abs()));
            ensure!(same(joint.translation, turned(bone.translation)) && same(joint.scale, [wide, high, deep]), "the bone {name} was moved or has another size. {KEEP}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
