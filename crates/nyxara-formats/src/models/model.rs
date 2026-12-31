//! The game's shapes. A `.zdr` file has one, a `.zdd` file a set of them, a `.zft` file those of something that moves or
//! breaks. Here a shape is a drawable: geometries with one shader each, and maybe a skeleton. A `.zvert` file has
//! vertices only, which take the place of another file's.
//!
//! Only the finest level of detail is read. The parts of the work:
//! `search.rs` finds the drawables of a file, `vertices.rs` and `meshlets.rs` read their two buffers, `shaders.rs` tells
//! which textures they have, `skeleton.rs` their bones, `people.rs` puts people together, `gltf.rs` writes glTF files.

pub mod gltf;
pub mod meshlets;
mod people;
pub mod search;
mod shaders;
mod skeleton;
pub mod vertices;

pub use gltf::{glb, glb_with, lines, scene, upright, BoneMove, Extras, Move, Placed, PANE};
pub use people::{face_albedos, join, kit_albedo, part_albedo, part_stem, FACE_ROOT};
pub use search::{member_names, members};
pub use shaders::{maps, settle_terrain, shader_names, shader_textures};
pub use skeleton::hang;

use meshlets::Meshlets;
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Resource;
use search::{search, Buffers, Found};
use vertices::{Vertices, POSITION};

/// What a shader has in place of a texture's hash if it has none.
pub const NO_TEXTURE: u64 = 0x5D7A_3A87_CC19_967D;

#[derive(Clone, Default)]
pub struct Geometry {
    /// Which of the drawable's shaders draws it.
    pub shader: usize,
    /// Three for each triangle.
    pub indices: Vec<u32>,
    pub positions: Vec<[f32; 3]>,
    /// One for each vertex, with length 1, or none at all.
    pub normals: Vec<[f32; 3]>,
    /// Where in its pictures each vertex is.
    pub uvs: Option<Vec<[f32; 2]>>,
    /// The same for up to three more kinds of pictures, each empty if there is none: the first is for patterns that repeat,
    /// such as cloth and metal, the other two are for the brows and the hair painted on heads.
    pub sheets: [Vec<[f32; 2]>; 3],
    /// The first colour of each vertex, or nothing. On clothes and weapons, a quarter of its green is the number of the
    /// material (`surface.rs`).
    pub marks: Vec<[u8; 4]>,
    /// The regions of each vertex of what people wear (`cover.rs`), or nothing.
    pub regions: Vec<[u8; 2]>,
    /// A colour to draw each vertex with, from 0 to 1. No file has these; `hair.rs` makes them.
    pub tints: Vec<[f32; 3]>,
    /// How much each vertex follows up to eight bones, of 255, and which: places in the drawable's `bones`. Both are empty
    /// for a shape that does not bend.
    pub weights: Vec<[u8; 8]>,
    pub joints: Vec<[u16; 8]>,
    /// The bone that a shape hangs on that does not bend, such as a blade of a fan. Its places count from there: `hang` puts
    /// it where it is.
    pub holder: Option<u16>,
    pub morphs: Vec<Morph>,
}

#[derive(Clone)]
pub struct Bone {
    pub hash: u32,
    /// Empty if only the hash is known.
    pub name: String,
    /// The matrix from the model's space to the bone's, column by column. In the game's files the fourth row means nothing.
    pub inverse_bind: [f32; 16],
    pub parent: Option<usize>,
    /// The hash of the bone of the body that this one belongs to, 0 if it is none of a piece of clothing. Its matrix counts
    /// from there and not from the model, and if it has no parent, so does its place.
    pub under: u32,
    /// The place in the parent's space, as the game counts it: a quaternion with w last, and x, y, z with z up.
    pub scale: [f32; 3],
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
}

impl Bone {
    /// A bone that is known by its hash only, in the middle of the model.
    pub fn unknown(hash: u32) -> Bone {
        let inverse_bind = std::array::from_fn(|at| if at % 5 == 0 { 1.0 } else { 0.0 });
        Bone { hash, name: String::new(), inverse_bind, parent: None, under: 0, scale: [1.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], translation: [0.0; 3] }
    }
}

/// What a shader looks like if no picture says it, or on top of what one says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// Red, green, blue and alpha, from 0 to 1, as light and not as a screen counts it.
    pub colour: [f32; 4],
    /// How much of a metal it is and how rough, from 0 to 1.
    pub metal: f32,
    pub rough: f32,
}

/// What glTF can say of a surface besides its colours, its metal and how rough it is. All go from 0 to 1, and 0 is nothing of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct More {
    /// A clear layer on top, such as that of a car's paint, and how rough that is.
    pub coat: [f32; 2],
    /// The colour of a soft shine at the edges, such as that of velvet, and how wide it is.
    pub sheen: Option<([f32; 3], f32)>,
    /// How strongly it reflects what is not metal. None is as usual.
    pub gloss: Option<f32>,
    /// Reflections that are longer in one direction, such as those of hair and brushed metal, and the angle of that.
    pub brushed: [f32; 2],
    /// Colours that change with the angle.
    pub shimmer: f32,
    /// How much light goes through, as through glass.
    pub through: f32,
    /// Red, green and blue of its own light, and how many times brighter than white that is.
    pub glow: Option<([f32; 3], f32)>,
}

/// The pictures of a surface that shines by itself, such as a neon sign. A clip can move one of them over the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// The texture with its light.
    pub light: u64,
    /// The texture that says which of it is lit now, if there is one: that is what a clip moves then, and not the light.
    pub lit: Option<u64>,
    /// Where the one that a clip moves lies: 0 is as the colours do, and 1 to 3 are the geometry's `sheets`.
    pub set: usize,
}

/// How the surfaces of a shader are drawn.
pub mod drawn {
    pub const SOLID: u8 = 0;
    /// Its picture has holes, such as a fence or leaves.
    pub const HOLES: u8 = 1;
    /// One can see through it as far as its picture says: glass, the covers of lamps, water.
    pub const SHEER: u8 = 2;
    /// It lies on another surface: dirt, lettering, the lines on a road.
    pub const LAID: u8 = 3;
    /// The game needs it for something else and never shows it.
    pub const UNSEEN: u8 = 4;
}

/// Another form that a shape can take: how far each of some vertices moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Morph {
    pub name: String,
    /// The vertices in rising order, each with its way.
    pub moves: Vec<(u32, [f32; 3])>,
}

#[derive(Clone, Default)]
pub struct Drawable {
    /// The name it gets in a glTF file; if this is empty, it gets the file's name and a number.
    pub name: String,
    /// Parents come before their children. If this is empty and the geometries have joints, they follow the bones of the
    /// drawable before it, see `join`.
    pub bones: Vec<Bone>,
    pub geometries: Vec<Geometry>,
    /// Of each shader, the texture with its colours.
    pub diffuse: Vec<Option<u64>>,
    /// Of each shader, the texture with its normals. The list may be shorter than `diffuse`, like the next two.
    pub bump: Vec<Option<u64>>,
    /// Of each shader, a picture with how rough it is in green and how much of a metal in blue. `surface.rs` makes them.
    pub shine: Vec<Option<u64>>,
    /// Of each shader, how it is drawn: see `drawn`. The list may be shorter, the rest being solid.
    pub clear: Vec<u8>,
    /// Of each shader, how it looks besides its pictures. Vehicles have this.
    pub finish: Vec<Option<Finish>>,
    /// Of each shader, what else there is to say. The list may be shorter, or empty.
    pub more: Vec<Option<More>>,
    /// Of each shader, the pictures of its own light. The list may be shorter, or empty.
    pub glows: Vec<Option<Glow>>,
    /// The game does not show it on a whole object: see `spare`.
    pub spare: bool,
}

impl Drawable {
    /// Another shader like `shader`, for a part of its geometries to have. Says its number.
    pub fn shader_like(&mut self, shader: usize) -> usize {
        let new = self.diffuse.len();
        for list in [&mut self.diffuse, &mut self.bump, &mut self.shine] {
            let same = list.get(shader).copied().flatten();
            list.resize(new, None);
            list.push(same);
        }
        let clear = self.clear.get(shader).copied().unwrap_or(0);
        self.clear.resize(new, 0);
        self.clear.push(clear);
        let finish = self.finish.get(shader).copied().flatten();
        self.finish.resize(new, None);
        self.finish.push(finish);
        let more = self.more.get(shader).copied().flatten();
        self.more.resize(new, None);
        self.more.push(more);
        let glow = self.glows.get(shader).copied().flatten();
        self.glows.resize(new, None);
        self.glows.push(glow);
        new
    }
}

impl Geometry {
    /// Some of its triangles, with the vertices that they need and no others.
    pub fn part(&self, indices: &[u32]) -> Geometry {
        let mut new_of = vec![u32::MAX; self.positions.len()];
        let mut kept: Vec<usize> = Vec::new();
        let indices = indices.iter().map(|index| {
            let new = &mut new_of[*index as usize];
            if *new == u32::MAX {
                *new = kept.len() as u32;
                kept.push(*index as usize);
            }
            *new
        }).collect();
        fn of<T: Copy>(list: &[T], kept: &[usize]) -> Vec<T> {
            // some lists are empty
            kept.iter().filter_map(|place| list.get(*place).copied()).collect()
        }
        Geometry {
            shader: self.shader,
            indices,
            positions: of(&self.positions, &kept),
            normals: of(&self.normals, &kept),
            uvs: self.uvs.as_ref().map(|uvs| of(uvs, &kept)),
            sheets: std::array::from_fn(|set| of(&self.sheets[set], &kept)),
            marks: of(&self.marks, &kept),
            regions: of(&self.regions, &kept),
            tints: of(&self.tints, &kept),
            weights: of(&self.weights, &kept),
            joints: of(&self.joints, &kept),
            holder: self.holder,
            morphs: self.morphs.iter().map(|morph| {
                let mut moves: Vec<(u32, [f32; 3])> = morph.moves.iter().filter_map(|(at, way)| new_of.get(*at as usize).filter(|new| **new != u32::MAX).map(|new| (*new, *way))).collect();
                moves.sort_unstable_by_key(|one| one.0);
                Morph { name: morph.name.clone(), moves }
            }).collect(),
        }
    }
}

pub fn open(bytes: &[u8], first: usize) -> Result<Resource<'_>> {
    ensure!(first <= bytes.len(), "the file is shorter than its first block");
    Ok(Resource::new(bytes, first))
}

/// All drawables of a file, `first` being the length of its first block.
pub fn drawables(bytes: &[u8], first: usize) -> Result<Vec<Drawable>> {
    let file = open(bytes, first)?;
    search(&file).iter().map(|found| drawable(&file, found)).collect()
}

/// Whether the drawable at `at` is not to be seen on a whole object. It has the shaders of the first drawable then, and is either
/// how the object looks when it is broken, which its name says, or a coarse shape that is drawn at no time, for something else.
fn spare(file: &Resource, at: usize) -> bool {
    let damaged = || file.near(at + 0xC0).is_some_and(|name| file.bytes[name..file.first].starts_with(b"damaged\0"));
    // when each of the four levels of detail is drawn, as in `shaders.rs`
    let never = || file.get::<[u32; 4]>(at + 0x80).is_ok_and(|passes| passes == [0; 4]);
    file.near(at + 0x10).is_none() && (damaged() || never())
}

/// Leaves out what the game does not show on a whole object. The drawables stay, so that the others keep their numbers.
pub fn whole(drawables: &mut [Drawable]) {
    drawables.iter_mut().filter(|drawable| drawable.spare).for_each(|drawable| drawable.geometries.clear());
}

fn drawable(file: &Resource, found: &Found) -> Result<Drawable> {
    let mut bones = skeleton::read(file, found.at).unwrap_or_else(|error| {
        eprintln!("the skeleton at 0x{:X} cannot be read: {error:#}", found.at);
        Vec::new()
    });
    let mut geometries = Vec::new();
    for model in &found.models {
        let shader_of = file.near(model.at + 0x20);
        for (number, (at, buffers)) in model.geometries.iter().enumerate() {
            let about = || format!("the geometry at 0x{at:X}");
            let mut geometry = geometry(file, buffers).with_context(about)?;
            geometry.shader = match shader_of {
                Some(list) => file.get::<u16>(list + 2 * number).with_context(about)?.into(),
                None => 0,
            };
            if let Err(error) = skeleton::attach(file, model.at, &mut bones, &mut geometry) {
                eprintln!("{}: {error:#}; it will not bend", about());
                geometry.joints.clear();
                geometry.weights.clear();
            }
            geometry.holder = skeleton::holder(file, model.at, &bones);
            geometries.push(geometry);
        }
    }
    if bones.is_empty() {
        // `gltf.rs` would look for these joints in the drawable before
        for geometry in &mut geometries {
            geometry.joints.clear();
            geometry.weights.clear();
        }
    }
    let shaders = shaders::read(file, found.shaders);
    Ok(Drawable {
        spare: spare(file, found.at),
        geometries,
        diffuse: shaders.iter().map(shaders::Shader::colours).collect(),
        bump: shaders.iter().map(shaders::Shader::normals).collect(),
        clear: shaders.iter().map(shaders::Shader::drawn).collect(),
        glows: shaders.iter().map(shaders::Shader::glow).collect(),
        bones,
        ..Default::default()
    })
}

fn geometry(file: &Resource, buffers: &Buffers) -> Result<Geometry> {
    let indices = Meshlets::read(file, buffers.meshlets)?.corners()?;
    // the vertices behind the last one that a triangle has are of no use
    let count = indices.iter().max().map_or(0, |last| *last as usize + 1);
    let vertices = Vertices::read(file, buffers.vertices)?;
    let missing = |what: &str, error: nyxara_core::error::Error| eprintln!("a geometry without its {what}: {error:#}");
    let (joints, weights) = vertices.skin(count).unwrap_or_else(|error| {
        missing("bones", error);
        Default::default()
    });
    let normals = vertices.normals(count).unwrap_or_else(|error| {
        missing("normals", error);
        Vec::new()
    });
    Ok(Geometry {
        positions: vertices.positions(count)?,
        uvs: vertices.uvs(0, count)?,
        sheets: [1, 2, 3].map(|set| vertices.uvs(set, count).ok().flatten().unwrap_or_default()),
        marks: vertices.colours(count).unwrap_or_default(),
        regions: vertices.regions(count).unwrap_or_default(),
        normals,
        indices,
        joints,
        weights,
        ..Default::default()
    })
}

/// The sets of vertices in a `.zvert` file, as drawables of loose points: which triangles they are for, it does not say.
pub fn vertex_sets(bytes: &[u8], first: usize) -> Result<Vec<Drawable>> {
    let file = open(bytes, first)?;
    let list = file.near(0x10).context("this is no list of vertex buffers")?;
    let sets = 0..file.get::<u16>(0x18)? as usize;
    sets.map(|number| {
        let positions = || {
            let vertices = Vertices::read(&file, file.near(list + 8 * number).context("there is no buffer")?)?;
            vertices.positions(vertices.room(POSITION)?)
        };
        let positions = positions().with_context(|| format!("set {number} of the vertices"))?;
        let points = Geometry { positions, shader: usize::MAX, ..Default::default() };
        Ok(Drawable { geometries: vec![points], ..Default::default() })
    }).collect()
}

/// Whether this is the cube that people's files have where a hairstyle has no model: 24 corners, each a quarter of a metre
/// from the middle in every direction.
pub fn is_stand_in_box(drawable: &Drawable) -> bool {
    let corners = || drawable.geometries.iter().flat_map(|geometry| &geometry.positions);
    let sides = drawable.geometries.iter().map(|geometry| geometry.indices.len()).sum::<usize>();
    (corners().count(), sides) == (24, 36) && corners().flatten().all(|number| (number.abs() - 0.25).abs() < 1e-6)
}

#[cfg(any(test, feature = "testing"))]
pub mod making;
#[cfg(test)]
mod tests;
