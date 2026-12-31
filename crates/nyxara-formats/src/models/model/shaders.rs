//! The shaders of a drawable: which kind each is and which textures it has. A shader has a list of its values, the textures
//! first: the hash of what a value is for, and its place among the shader's addresses of textures.

use nyxara_core::error::Result;
use nyxara_core::resource::Resource;
use nyxara_formats::models::model::search::search;
use nyxara_formats::models::model::{drawn, open, Drawable, Glow, NO_TEXTURE};
use nyxara_formats::stores::Stores;
use nyxara_formats::surface::id;

/// What a shader's textures are for: its colours (`DiffuseTex`), and its normals (`BumpTex`, or `Lyr0NormalTex` where a shader
/// has several layers, the first of which is shown).
const COLOURS: u32 = 0xC8E8_C282;
const NORMALS: [u32; 2] = [0x1E77_BF4C, 0x84C6_9350];
/// The shaders of the ground have no colours of their own: they lay a picture of the whole tile as seen from above over
/// four layers of ground that repeat. These are that picture and the first of the layers.
const GROUND: [u32; 2] = [0x3FB7_964F, 0x32B9_DF09];
/// What to take for a shader without colours, the best first: the upper layers of walls and roads that wear off, then
/// the ground. The names behind these hashes are unknown; looking at the pictures showed what they are.
const INSTEAD: [u32; 4] = [0x3463_94EA, 0x7D4F_12E2, GROUND[0], GROUND[1]];

/// The light of a shader (`EmissiveTex`), and what says which of it is lit (`EmissiveAnimatedTexture`, `EmissiveScrollingTexture`).
/// The latter two each have their own places on the surface.
const LIGHT: u32 = 0x8E0D_63EE;
const LIT: [(u32, usize); 2] = [(0x5737_DCCA, 2), (0xE5B0_43D3, 1)];
/// Its light is a layer of its own, with its own places.
const LAYER: u32 = id("standard_emissive_layer");

/// Where wipers clean a windscreen, and the lid that keeps the water out of a boat. The game needs these shapes and never shows them.
const HELPERS: [u32; 2] = [id("windshield_wipermask"), id("vehicle_water_stencil")];

/// When the game draws a shader, a bit for each: with the solid surfaces, with what one can see through, with what lies on other
/// surfaces, with what has holes, and with the water.
mod pass {
    pub const SOLID: u8 = 0x01;
    pub const SHEER: u8 = 0x02;
    pub const LAID: u8 = 0x04;
    pub const HOLES: u8 = 0x08;
    pub const WATER: u8 = 0x40;
}

#[derive(Default)]
pub struct Shader {
    /// The hash of its name.
    pub name: u32,
    /// What each texture is for, and its hash; None if the shader has room for one but none is given.
    pub textures: Vec<(u32, Option<u64>)>,
    /// The bits of `pass`. Without any, nothing is known.
    pub passes: u8,
}

/// Which texture is given at place `number` in a shader's list at `list`.
fn texture(file: &Resource, list: Option<usize>, number: usize) -> Option<u64> {
    let texture = file.near(list? + 8 * number)?;
    let name = file.near(texture + 0x30)?;
    file.get(name + 8).ok().filter(|hash| *hash != NO_TEXTURE)
}

impl Shader {
    fn read(file: &Resource, at: usize) -> Shader {
        let list = file.near(at + 0x10);
        let textures = file.near(at + 0x20).map_or_else(Vec::new, |values| {
            let count = file.get::<u8>(values + 1).unwrap_or(0);
            let row = |number| file.get::<[u32; 2]>(values + 8 + 8 * number as usize).ok();
            // the place is given in bytes of a list with half as long rows
            (0..count).map_while(row).map(|[what, place]| (what, texture(file, list, place as usize / 4))).collect()
        });
        Shader { name: file.get(at).unwrap_or(0), textures, passes: file.get(at + 0x3C).unwrap_or(0) }
    }

    fn find(&self, what: u32) -> Option<u64> {
        self.textures.iter().find(|texture| texture.0 == what)?.1
    }

    /// The texture that shows best what it looks like. `NO_TEXTURE` tells that it could have one, as for paint and skin:
    /// their colour comes from elsewhere.
    pub fn colours(&self) -> Option<u64> {
        let open = self.textures.iter().any(|texture| texture.0 == COLOURS).then_some(NO_TEXTURE);
        self.find(COLOURS).or_else(|| INSTEAD.iter().find_map(|what| self.find(*what))).or(open)
    }

    pub fn normals(&self) -> Option<u64> {
        NORMALS.iter().find_map(|what| self.find(*what))
    }

    pub fn glow(&self) -> Option<Glow> {
        let lit = LIT.iter().find_map(|(what, set)| Some((self.find(*what)?, *set)));
        let set = lit.map_or(usize::from(self.name == LAYER), |(_, set)| set);
        Some(Glow { light: self.find(LIGHT)?, lit: lit.map(|(hash, _)| hash), set })
    }

    /// How it is drawn, as `drawn` has it.
    pub fn drawn(&self) -> u8 {
        let has = |bit: u8| self.passes & bit != 0;
        match self.passes {
            _ if HELPERS.contains(&self.name) => drawn::UNSEEN,
            0 => drawn::SOLID,
            _ if has(pass::WATER) => drawn::SHEER,
            _ if has(pass::LAID) => drawn::LAID,
            _ if has(pass::SHEER) => drawn::SHEER,
            _ if has(pass::HOLES) => drawn::HOLES,
            _ if has(pass::SOLID) => drawn::SOLID,
            // only for shadows, or for places where something else is left out
            _ => drawn::UNSEEN,
        }
    }

    fn given(&self) -> Vec<(u32, u64)> {
        self.textures.iter().filter_map(|&(what, hash)| Some((what, hash?))).collect()
    }
}

/// The shaders in the group at `group`.
pub fn read(file: &Resource, group: Option<usize>) -> Vec<Shader> {
    let list = group.and_then(|group| Some((file.near(group + 0x10)?, file.get::<u16>(group + 0x18).ok()?)));
    let Some((list, count)) = list else { return Vec::new() };
    (0..count as usize).map(|number| file.near(list + 8 * number).map(|at| Shader::read(file, at)).unwrap_or_default()).collect()
}

/// Something of each shader of each drawable, in the order of `drawables`.
fn each<T>(bytes: &[u8], first: usize, what: impl Fn(&Shader) -> T) -> Result<Vec<Vec<T>>> {
    let file = open(bytes, first)?;
    Ok(search(&file).iter().map(|found| read(&file, found.shaders).iter().map(&what).collect()).collect())
}

/// The names of the shaders, as hashes.
pub fn shader_names(bytes: &[u8], first: usize) -> Result<Vec<Vec<u32>>> {
    each(bytes, first, |shader| shader.name)
}

/// The textures of the shaders, and what each is for.
pub fn shader_textures(bytes: &[u8], first: usize) -> Result<Vec<Vec<Vec<(u32, u64)>>>> {
    each(bytes, first, Shader::given)
}

/// Each texture that a file has, with all it is for.
pub fn maps(bytes: &[u8], first: usize) -> Result<Vec<(u64, Vec<u32>)>> {
    let mut maps: Vec<(u64, Vec<u32>)> = Vec::new();
    for (what, hash) in shader_textures(bytes, first)?.into_iter().flatten().flatten() {
        let place = maps.iter().position(|map| map.0 == hash).unwrap_or_else(|| {
            maps.push((hash, Vec::new()));
            maps.len() - 1
        });
        if !maps[place].1.contains(&what) {
            maps[place].1.push(what);
        }
    }
    Ok(maps)
}

/// In towns, the picture over the ground is no picture: it is a narrow strip of colours for different heights and would
/// show as stripes. Only the square ones are laid over the ground; for the others, this takes the first layer.
pub fn settle_terrain(drawables: &mut [Drawable], bytes: &[u8], first: usize, stores: &Stores) {
    let Ok(textures) = shader_textures(bytes, first) else { return };
    for (drawable, shaders) in drawables.iter_mut().zip(textures) {
        for (colours, textures) in drawable.diffuse.iter_mut().zip(shaders) {
            let find = |what: u32| textures.iter().find(|texture| texture.0 == what).map(|texture| texture.1);
            let [above, layer] = GROUND.map(find);
            if above.is_none() || *colours != above || layer.is_none() {
                continue;
            }
            let square = above.and_then(|hash| stores.describe(hash)).is_some_and(|(width, height, ..)| width == height);
            if !square {
                *colours = layer;
            }
        }
    }
}
