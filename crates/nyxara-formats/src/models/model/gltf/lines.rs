//! Hair as lines in a glTF file: see `hair/curves.rs`.

use nyxara_core::error::Result;
use nyxara_formats::hair::{curves::sort, Grown, Hair};
use nyxara_formats::model::{vertices::bounds, Bone};
use nyxara_formats::models::model::gltf::{turned, Writer, BYTES, SHORTS, VERTICES, WORDS};
use serde_json::{json, Value};

/// A material that is as dark as the colours of the points say.
fn material(sort: &str) -> Value {
    json!({ "name": sort, "doubleSided": true, "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 0.5 } })
}

impl Writer {
    fn single(&mut self, bytes: Vec<u8>, kind: u32, count: usize) -> usize {
        let view = self.view(bytes, Some(VERTICES));
        self.accessors.add(json!({ "bufferView": view, "componentType": kind, "count": count, "type": "SCALAR" }))
    }

    fn lines(&mut self, part: &Grown, bends: bool) {
        let points: Vec<[f32; 3]> = part.hairs.iter().flat_map(|hair| &hair.line).copied().map(turned).collect();
        let count = points.len();
        if count == 0 { return; }
        let [low, high] = bounds(&points);
        let places = self.floats(points.into_iter(), "VEC3", Some(VERTICES));
        (self.accessors.0[places]["min"], self.accessors.0[places]["max"]) = (json!(low), json!(high));
        // what a hair has once stands at each of its points, for glTF knows only points
        let each = |own: &dyn Fn(&Hair) -> f32| -> Vec<u8> { part.hairs.iter().flat_map(|hair| std::iter::repeat_n(own(hair), hair.line.len())).flat_map(f32::to_le_bytes).collect() };
        let roots: Vec<[f32; 2]> = part.hairs.iter().flat_map(|hair| std::iter::repeat_n(hair.uv, hair.line.len())).collect();
        let colours: Vec<[f32; 3]> = part.hairs.iter().flat_map(|hair| &hair.colours).copied().collect();
        let mut attributes = json!({
            "POSITION": places,
            "COLOR_0": self.floats(colours.into_iter(), "VEC3", Some(VERTICES)),
            "_ROOT_UV": self.floats(roots.into_iter(), "VEC2", Some(VERTICES)),
            "_WIDTH": self.single(part.hairs.iter().flat_map(|hair| &hair.widths).flat_map(|width| width.to_le_bytes()).collect(), nyxara_formats::models::model::gltf::FLOATS, count),
            "_CLUMP": self.single(each(&|hair| hair.bundle as f32), nyxara_formats::models::model::gltf::FLOATS, count),
            "_VARIANT": self.single(each(&|hair| f32::from(hair.which)), nyxara_formats::models::model::gltf::FLOATS, count),
        });
        let follows: Vec<_> = part.hairs.iter().filter_map(|hair| Some((hair.follows?, hair.line.len()))).collect();
        let bends = bends && follows.len() == part.hairs.len();
        if bends {
            for set in 0..2 {
                let four = 4 * set..4 * set + 4;
                let joints = follows.iter().flat_map(|((joints, _), points)| joints[four.clone()].repeat(*points)).flat_map(u16::to_le_bytes);
                let joints = self.view(joints, Some(VERTICES));
                attributes[format!("JOINTS_{set}")] = self.accessors.add(json!({ "bufferView": joints, "componentType": SHORTS, "count": count, "type": "VEC4" })).into();
                let weights = self.view(follows.iter().flat_map(|((_, weights), points)| weights[four.clone()].repeat(*points)), Some(VERTICES));
                attributes[format!("WEIGHTS_{set}")] = self.accessors.add(json!({ "bufferView": weights, "componentType": BYTES, "normalized": true, "count": count, "type": "VEC4" })).into();
            }
        }
        let mut start = 0u32;
        let mut pairs = Vec::new();
        for hair in &part.hairs {
            let end = start + hair.line.len() as u32;
            pairs.extend((start..end.saturating_sub(1)).flat_map(|point| [point, point + 1]));
            start = end;
        }
        let pieces = pairs.len();
        let view = self.view(pairs.into_iter().flat_map(u32::to_le_bytes), None);
        let indices = self.accessors.add(json!({ "bufferView": view, "componentType": WORDS, "count": pieces, "type": "SCALAR" }));
        let sort = sort(&part.name);
        let material = self.materials.add(material(sort));
        let lengths: Vec<usize> = part.hairs.iter().map(|hair| hair.line.len()).collect();
        const LINES: u32 = 1;
        let mesh = self.meshes.add(json!({
            "name": part.name, "primitives": [{ "attributes": attributes, "indices": indices, "mode": LINES, "material": material }],
            "extras": { "hairs": part.hairs.len(), "points_per_hair": lengths, "sort": sort },
        }));
        let mut node = json!({ "name": part.name, "mesh": mesh });
        if bends { node["skin"] = 0.into(); }
        let node = self.nodes.add(node);
        self.roots.push(node);
    }
}

pub fn lines(name: &str, parts: &[Grown], bones: &[Bone]) -> Result<Vec<u8>> {
    let mut writer = Writer::default();
    if !bones.is_empty() { writer.skeleton(name, bones); }
    for part in parts { writer.lines(part, !bones.is_empty()); }
    writer.finish()
}
