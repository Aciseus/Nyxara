//! What a glTF file can have besides what is needed to look at a model and to change it: everything that the game's file says
//! of each vertex, surfaces with a clear coat or a soft shine, other forms of a shape, and movement.

use nyxara_formats::model::{Bone, Drawable, Geometry, More};
use nyxara_formats::models::model::gltf::{turned, Writer, BYTES, FLOATS, SHORTS, VERTICES, WORDS};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// What to add. Without any of it a file is as small as it can be.
#[derive(Default)]
pub struct Extras<'a> {
    /// All that is known of each vertex and surface.
    pub all: bool,
    /// Vertices that are the same in everything become one. Meshlets have such where they meet.
    pub weld: bool,
    /// The file is only for Nyxara's own window, which takes the game's normals as they are.
    pub shown: bool,
    pub moves: &'a [Move],
}

/// A movement of the bones, and of the forms of shapes. It has glTF's axes already.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub name: String,
    /// When each picture is, in seconds.
    pub times: Vec<f32>,
    pub bones: Vec<BoneMove>,
    /// For each picture how much of each form a shape has, from 0 to 1.
    pub forms: Vec<Vec<f32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoneMove {
    /// The hash of the bone's name; 0 is the whole body.
    pub bone: u32,
    /// For each picture, or only one if all are the same, or nothing if the clip does not say it.
    pub turns: Option<Vec<[f32; 4]>>,
    pub places: Option<Vec<[f32; 3]>>,
}

/// A model at a place in a scene.
pub struct Placed {
    /// Which of the scene's models it is.
    pub model: usize,
    pub name: String,
    pub place: [f32; 3],
    /// x, y, z and w, as the game counts it.
    pub turn: [f32; 4],
    /// Across and up.
    pub scale: [f32; 2],
}

/// The bits of all that a vertex has, to find others like it.
fn key(geometry: &Geometry, at: usize) -> Vec<u32> {
    fn floats<const N: usize>(list: &[[f32; N]], at: usize) -> impl Iterator<Item = u32> + '_ {
        list.get(at).into_iter().flatten().map(|number| number.to_bits())
    }
    let mut key: Vec<u32> = floats(&geometry.positions, at).chain(floats(&geometry.normals, at)).chain(floats(&geometry.tints, at)).collect();
    key.extend(geometry.uvs.iter().chain(&geometry.sheets).flat_map(|set| floats(set, at)));
    key.extend(geometry.marks.get(at).map(|mark| u32::from_le_bytes(*mark)));
    key.extend(geometry.regions.get(at).map(|region| u32::from(u16::from_le_bytes(*region))));
    key.extend(geometry.joints.get(at).into_iter().flatten().map(|joint| u32::from(*joint)));
    key.extend(geometry.weights.get(at).into_iter().flatten().map(|weight| u32::from(*weight)));
    for morph in &geometry.morphs {
        let way = morph.moves.binary_search_by_key(&(at as u32), |one| one.0).map_or([0.0; 3], |place| morph.moves[place].1);
        key.extend(way.map(f32::to_bits));
    }
    key
}

/// The same shape with each vertex only once.
pub fn weld(geometry: &Geometry) -> Geometry {
    let mut first: HashMap<Vec<u32>, u32> = HashMap::new();
    let same: Vec<u32> = (0..geometry.positions.len()).map(|at| *first.entry(key(geometry, at)).or_insert(at as u32)).collect();
    if geometry.indices.is_empty() || first.len() == same.len() {
        return geometry.clone();
    }
    // a triangle with two corners in one place is none
    let corners = geometry.indices.chunks_exact(3).map(|three| [0, 1, 2].map(|corner| same[three[corner] as usize])).filter(|[a, b, c]| a != b && b != c && a != c);
    geometry.part(&corners.flatten().collect::<Vec<u32>>())
}

/// Which way the first picture's x goes at each vertex, and on which side its y is. The game's files do not have this, and
/// programs that make it themselves do not all do it the same way.
pub fn tangents(geometry: &Geometry) -> Option<Vec<[f32; 4]>> {
    let count = geometry.positions.len();
    let uvs = geometry.uvs.as_ref().filter(|uvs| uvs.len() == count && geometry.normals.len() == count)?;
    let take = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] { std::array::from_fn(|axis| a[axis] - b[axis]) };
    let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|axis| a[axis] * b[axis]).sum::<f32>();
    let mut sums = vec![([0f32; 3], [0f32; 3]); count];
    for three in geometry.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|corner| three[corner] as usize);
        let (first, second) = (take(geometry.positions[b], geometry.positions[a]), take(geometry.positions[c], geometry.positions[a]));
        let ([u1, v1], [u2, v2]) = ([0, 1].map(|axis| uvs[b][axis] - uvs[a][axis]), [0, 1].map(|axis| uvs[c][axis] - uvs[a][axis]));
        let size = u1 * v2 - u2 * v1;
        if size.abs() < 1e-12 {
            continue;
        }
        for corner in [a, b, c] {
            for axis in 0..3 {
                sums[corner].0[axis] += (first[axis] * v2 - second[axis] * v1) / size;
                // y of a picture goes down, and that of its normals up
                sums[corner].1[axis] -= (second[axis] * u1 - first[axis] * u2) / size;
            }
        }
    }
    Some(sums.into_iter().zip(&geometry.normals).map(|((x, y), &normal)| {
        let along = dot(x, normal);
        let flat: [f32; 3] = std::array::from_fn(|axis| x[axis] - normal[axis] * along);
        let length = dot(flat, flat).sqrt();
        // any direction along the surface where the picture says none
        let [nx, ny, nz] = normal;
        let side = if length > 1e-6 { flat.map(|part| part / length) } else if nx.abs() < 0.9 { unit([0.0, nz, -ny]) } else { unit([-nz, 0.0, nx]) };
        let cross = [ny * side[2] - nz * side[1], nz * side[0] - nx * side[2], nx * side[1] - ny * side[0]];
        let [a, b, c] = turned(side);
        [a, b, c, if dot(cross, y) < 0.0 { -1.0 } else { 1.0 }]
    }).collect())
}

fn unit(way: [f32; 3]) -> [f32; 3] {
    let length = way.iter().map(|part| part * part).sum::<f32>().sqrt();
    if length > 1e-6 { way.map(|part| part / length) } else { [1.0, 0.0, 0.0] }
}

/// The extensions of glTF for a surface, by their names.
pub fn extensions(more: &More) -> Map<String, Value> {
    let mut all = Map::new();
    if more.coat[0] > 0.0 {
        all.insert("KHR_materials_clearcoat".into(), json!({ "clearcoatFactor": more.coat[0], "clearcoatRoughnessFactor": more.coat[1] }));
    }
    if let Some((colour, wide)) = more.sheen {
        all.insert("KHR_materials_sheen".into(), json!({ "sheenColorFactor": colour, "sheenRoughnessFactor": wide }));
    }
    if let Some(gloss) = more.gloss {
        all.insert("KHR_materials_specular".into(), json!({ "specularFactor": gloss }));
    }
    if more.brushed[0] > 0.0 {
        all.insert("KHR_materials_anisotropy".into(), json!({ "anisotropyStrength": more.brushed[0], "anisotropyRotation": more.brushed[1] }));
    }
    if more.shimmer > 0.0 {
        all.insert("KHR_materials_iridescence".into(), json!({ "iridescenceFactor": more.shimmer }));
    }
    if more.through > 0.0 {
        all.insert("KHR_materials_transmission".into(), json!({ "transmissionFactor": more.through }));
    }
    if let Some((_, strength)) = more.glow.filter(|glow| glow.1 > 1.0) {
        all.insert("KHR_materials_emissive_strength".into(), json!({ "emissiveStrength": strength }));
    }
    all
}

/// One turn after another, as quaternions with w last.
fn turn_on([a, b, c, d]: [f32; 4], [x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [d * x + a * w + b * z - c * y, d * y - a * z + b * w + c * x, d * z + a * y - b * x + c * w, d * w - a * x - b * y - c * z]
}

impl Writer {
    /// All else that the game's file says of each vertex: more sets of places in pictures, and in attributes of Nyxara's own
    /// the marks and the regions.
    pub(super) fn all_of(&mut self, geometry: &Geometry, attributes: &mut Map<String, Value>) {
        let count = geometry.positions.len();
        if let Some(tangents) = tangents(geometry) {
            attributes.insert("TANGENT".into(), self.floats(tangents.into_iter(), "VEC4", Some(VERTICES)).into());
        }
        let sets = geometry.sheets.iter().filter(|set| set.len() == count && geometry.uvs.is_some());
        for (number, set) in sets.enumerate() {
            attributes.insert(format!("TEXCOORD_{}", number + 1), self.floats(set.iter().copied(), "VEC2", Some(VERTICES)).into());
        }
        if geometry.marks.len() == count {
            let view = self.view(geometry.marks.iter().flatten().copied(), Some(VERTICES));
            attributes.insert("_MARK".into(), self.accessors.add(json!({ "bufferView": view, "componentType": BYTES, "normalized": true, "count": count, "type": "VEC4" })).into());
        }
        if geometry.regions.len() == count {
            // of 16 bits, as each vertex has to start at a multiple of 4 bytes
            let view = self.view(geometry.regions.iter().flatten().flat_map(|region| u16::from(*region).to_le_bytes()), Some(VERTICES));
            attributes.insert("_REGION".into(), self.accessors.add(json!({ "bufferView": view, "componentType": SHORTS, "count": count, "type": "VEC2" })).into());
        }
    }

    /// The other forms of a shape. Only the vertices that move are kept.
    pub(super) fn forms(&mut self, geometry: &Geometry) -> Vec<Value> {
        let count = geometry.positions.len();
        geometry.morphs.iter().map(|morph| {
            let ways: Vec<[f32; 3]> = morph.moves.iter().map(|one| turned(one.1)).collect();
            let limit = |pick: fn(f32, f32) -> f32| ways.iter().fold([0f32; 3], |limit, way| std::array::from_fn(|axis| pick(limit[axis], way[axis])));
            let mut accessor = json!({ "componentType": FLOATS, "count": count, "type": "VEC3", "min": limit(f32::min), "max": limit(f32::max) });
            if !ways.is_empty() {
                let places = self.view(morph.moves.iter().flat_map(|one| one.0.to_le_bytes()), None);
                let values = self.view(ways.iter().flatten().flat_map(|number| number.to_le_bytes()), None);
                accessor["sparse"] = json!({ "count": ways.len(), "indices": { "bufferView": places, "componentType": WORDS }, "values": { "bufferView": values } });
            }
            json!({ "POSITION": self.accessors.add(accessor) })
        }).collect()
    }

    /// The times of pictures, with the first and the last of them.
    fn clock(&mut self, times: &[f32]) -> usize {
        let accessor = self.floats(times.iter().map(|time| [*time]).collect::<Vec<_>>().into_iter(), "SCALAR", None);
        self.accessors.0[accessor]["min"] = json!([times.first()]);
        self.accessors.0[accessor]["max"] = json!([times.last()]);
        accessor
    }

    /// The times of pictures, and what a bone does at them. One that never changes has a single picture.
    fn channel<const N: usize>(&mut self, values: &[[f32; N]], kind: &str, times: &[f32], known: &mut HashMap<usize, usize>) -> Value {
        let still = values.windows(2).all(|two| two[0] == two[1]);
        let count = if still { 1 } else { values.len().min(times.len()) };
        let values = &values[..count];
        let input = match known.get(&count) {
            Some(known) => *known,
            None => {
                let accessor = self.clock(&times[..count]);
                known.insert(count, accessor);
                accessor
            }
        };
        json!({ "input": input, "output": self.floats(values.iter().copied(), kind, None), "interpolation": "LINEAR" })
    }

    /// How a bone is turned and where it is while the model is at rest. What a node does not say is no turn and no way.
    fn rest<const N: usize>(&self, node: usize, what: &str) -> [f32; N] {
        std::array::from_fn(|part| self.nodes.0[node][what][part].as_f64().map_or(if part == 3 { 1.0 } else { 0.0 }, |number| number as f32))
    }

    /// Whether a movement does not say how a body stands but what comes on top of that, such as an effort. All its turns are
    /// next to none, also those of bones that are turned far at rest. The 3D view goes by the same.
    fn is_added(&self, movement: &Move) -> bool {
        let far: Vec<f32> = movement.bones.iter().filter_map(|bone| {
            let [.., rest] = self.rest::<4>(*self.bones.get(&bone.bone)?, "rotation");
            let first = bone.turns.as_ref()?.first()?;
            (rest.abs() < 0.97).then_some(first[3].abs())
        }).collect();
        far.len() > 4 && far.iter().filter(|turn| **turn > 0.99).count() as f32 > 0.85 * far.len() as f32
    }

    /// The movements, for the bones that there are. What moves a bone that the model does not have is left out.
    pub(super) fn animations(&mut self, moves: &[Move], drawables: &[Drawable]) {
        for one in moves.iter().filter(|one| !one.times.is_empty()) {
            let (mut samplers, mut channels, mut times) = (Vec::new(), Vec::new(), HashMap::new());
            let added = self.is_added(one);
            let mut add = |sampler: Value, node: usize, path: &str| {
                samplers.push(sampler);
                channels.push(json!({ "sampler": samplers.len() - 1, "target": { "node": node, "path": path } }));
            };
            for bone in &one.bones {
                let Some(&node) = self.bones.get(&bone.bone) else { continue };
                if let Some(turns) = bone.turns.as_ref().filter(|turns| !turns.is_empty()) {
                    let rest = self.rest(node, "rotation");
                    let on: Vec<[f32; 4]> = if added { turns.iter().map(|turn| turn_on(rest, *turn)).collect() } else { Vec::new() };
                    add(self.channel(if added { &on } else { turns }, "VEC4", &one.times, &mut times), node, "rotation");
                }
                if let Some(places) = bone.places.as_ref().filter(|places| !places.is_empty()) {
                    let rest: [f32; 3] = self.rest(node, "translation");
                    let on: Vec<[f32; 3]> = if added { places.iter().map(|place| [0, 1, 2].map(|axis| rest[axis] + place[axis])).collect() } else { Vec::new() };
                    add(self.channel(if added { &on } else { places }, "VEC3", &one.times, &mut times), node, "translation");
                }
            }
            for (node, number) in self.changing.clone() {
                let forms = drawables[number].geometries.iter().map(|geometry| geometry.morphs.len()).max().unwrap_or(0);
                if one.forms.len() != one.times.len() || one.forms.iter().any(|picture| picture.len() != forms) { continue }
                let input = self.clock(&one.times);
                let output = self.floats(one.forms.iter().flatten().map(|share| [*share]).collect::<Vec<_>>().into_iter(), "SCALAR", None);
                add(json!({ "input": input, "output": output, "interpolation": "LINEAR" }), node, "weights");
            }
            if !channels.is_empty() {
                self.animations.add(json!({ "name": one.name, "samplers": samplers, "channels": channels }));
            }
        }
    }

    /// Puts what was made last, whose nodes hang on no other, at a place. `known` says whether it stands somewhere already: then it
    /// gets new nodes for the same meshes.
    pub(super) fn place(&mut self, nodes: &[usize], placed: &Placed, known: bool) {
        let children: Vec<usize> = nodes.iter().map(|&node| if known { self.nodes.add(self.nodes.0[node].clone()) } else { node }).collect();
        let [x, y, z, w] = placed.turn;
        let [a, b, c] = turned([x, y, z]);
        let [wide, high] = placed.scale;
        let node = self.nodes.add(json!({ "name": placed.name, "children": children, "translation": turned(placed.place), "rotation": [a, b, c, w], "scale": [wide, high, wide] }));
        self.roots.push(node);
    }

    pub(super) fn remember(&mut self, bones: &[Bone], first: usize, top: usize) {
        for (place, bone) in bones.iter().enumerate() { self.bones.entry(bone.hash).or_insert(first + place); }
        self.bones.entry(0).or_insert(top);
    }
}
