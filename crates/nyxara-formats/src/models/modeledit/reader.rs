//! Reads what a glTF file (`.glb`) says about shapes and skeletons, whichever program has written it.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::{value, Cursor};
use nyxara_formats::model::vertices::unit;
use serde_json::Value;
use std::collections::HashSet;

pub struct Given<'a> {
    json: Value,
    data: &'a [u8],
}

/// A primitive, with the game's axes and at its place in the model.
#[derive(Clone, Default)]
pub struct Shape {
    /// For messages.
    pub name: String,
    /// The numbers of the drawable and the geometry, if it still has them.
    pub place: Option<(usize, usize)>,
    pub material: Option<String>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// The node of a bone, still with the axes of glTF.
pub struct Joint<'a> {
    pub name: &'a str,
    pub translation: [f64; 3],
    pub scale: [f64; 3],
}

fn number(value: &Value) -> Option<usize> {
    value.as_u64().map(|number| number as usize)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// A list of exactly `N` numbers.
fn numbers<const N: usize>(value: &Value) -> Option<[f64; N]> {
    list(value).iter().map(|number| number.as_f64().unwrap_or(0.0)).collect::<Vec<_>>().try_into().ok()
}

/// Turns, stretches and moves, in this order: where the three axes lead, and where the middle does.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    axes: [[f64; 3]; 3],
    middle: [f64; 3],
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn mix(axes: &[[f64; 3]; 3], by: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|row| (0..3).map(|axis| axes[axis][row] * by[axis]).sum())
}

impl Pose {
    const NONE: Pose = Pose { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], middle: [0.0; 3] };

    fn of(node: &Value) -> Pose {
        if let Some(matrix) = numbers::<16>(&node["matrix"]) {
            let column = |number: usize| std::array::from_fn(|row| matrix[4 * number + row]);
            return Pose { axes: [column(0), column(1), column(2)], middle: column(3) };
        }
        let [x, y, z, w] = numbers(&node["rotation"]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let scale = numbers(&node["scale"]).unwrap_or([1.0; 3]);
        // a quaternion turns v to v + 2w(q x v) + 2q x (q x v), if it has length 1
        let size = (x * x + y * y + z * z + w * w).max(1e-24);
        let q = [x, y, z];
        let turn = |v: [f64; 3]| {
            let once = cross(q, v);
            let twice = cross(q, once);
            std::array::from_fn(|axis| v[axis] + 2.0 * (w * once[axis] + twice[axis]) / size)
        };
        let axes = std::array::from_fn(|axis| turn(Pose::NONE.axes[axis]).map(|number: f64| number * scale[axis]));
        Pose { axes, middle: numbers(&node["translation"]).unwrap_or([0.0; 3]) }
    }

    fn point(&self, point: [f64; 3]) -> [f64; 3] {
        let moved = mix(&self.axes, point);
        std::array::from_fn(|axis| moved[axis] + self.middle[axis])
    }

    /// The pose of a node on one with this pose.
    fn then(&self, node: &Pose) -> Pose {
        Pose { axes: node.axes.map(|axis| mix(&self.axes, axis)), middle: self.point(node.middle) }
    }

    /// What to do to normals so that they still stand on their faces: stretching one way flattens them the same way.
    fn for_normals(&self) -> [[f64; 3]; 3] {
        let [x, y, z] = self.axes;
        let planes = [cross(y, z), cross(z, x), cross(x, y)];
        let volume: f64 = x.iter().zip(planes[0]).map(|(a, b)| a * b).sum();
        if volume.abs() < 1e-18 {
            return Pose::NONE.axes;
        }
        planes.map(|plane| plane.map(|number| number / volume))
    }
}

/// The way back from the axes of glTF.
fn back([x, y, z]: [f64; 3]) -> [f32; 3] {
    [x as f32, -z as f32, y as f32]
}

impl<'a> Given<'a> {
    pub fn read(file: &'a [u8]) -> Result<Given<'a>> {
        ensure!(file.starts_with(b"glTF") && file.len() >= 20, "this is no glTF file (.glb). In Blender, export as glTF 2.0 with the format glTF Binary");
        let mut chunks = Cursor { bytes: file, at: 12 };
        let (mut json, mut data) = (None, None);
        while chunks.at + 8 <= file.len() {
            let length = chunks.get::<u32>()? as usize;
            let kind = chunks.get::<[u8; 4]>()?;
            let chunk = chunks.take(length).context("the glTF file is cut off")?;
            chunks.at = chunks.at.next_multiple_of(4);
            match &kind {
                b"JSON" if json.is_none() => json = Some(serde_json::from_slice(chunk).context("the glTF file cannot be read")?),
                b"BIN\0" if data.is_none() => data = Some(chunk),
                _ => {}
            }
        }
        Ok(Given { json: json.context("the glTF file is empty")?, data: data.unwrap_or(&[]) })
    }

    /// The values of an accessor, `N` numbers each. Whole numbers that stand for a part of 1 are turned into it.
    fn values<const N: usize>(&self, accessor: usize) -> Result<Vec<[f64; N]>> {
        let about = &self.json["accessors"][accessor];
        ensure!(about["sparse"].is_null(), "the file leaves out values that are 0 (sparse accessors): export it without that");
        let items = match about["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => 0,
        };
        ensure!(items == N, "list {accessor} has {items} numbers a vertex and not {N}");
        let part = about["normalized"].as_bool().unwrap_or(false);
        type Read = fn(&[u8], usize) -> Option<f64>;
        fn read<T: nyxara_core::resource::Value + Into<f64>>(bytes: &[u8], at: usize) -> Option<f64> {
            value::<T>(bytes, at).map(Into::into)
        }
        let (size, whole, read): (usize, f64, Read) = match number(&about["componentType"]) {
            Some(5120) => (1, i8::MAX.into(), read::<i8>),
            Some(5121) => (1, u8::MAX.into(), read::<u8>),
            Some(5122) => (2, i16::MAX.into(), read::<i16>),
            Some(5123) => (2, u16::MAX.into(), read::<u16>),
            Some(5125) => (4, 1.0, read::<u32>),
            Some(5126) => (4, 1.0, read::<f32>),
            _ => bail!("list {accessor} has unknown numbers"),
        };
        let view = &self.json["bufferViews"][number(&about["bufferView"]).with_context(|| format!("list {accessor} has no data"))?];
        let start = [&view["byteOffset"], &about["byteOffset"]].iter().filter_map(|offset| number(offset)).sum::<usize>();
        let step = number(&view["byteStride"]).unwrap_or(N * size);
        let one = |at: usize| {
            let number = read(self.data, at).context("the file is cut off")?;
            Ok::<_, nyxara_core::error::Error>(if part { (number / whole).max(-1.0) } else { number })
        };
        (0..number(&about["count"]).unwrap_or(0)).map(|item| {
            let mut values = [0.0; N];
            for (place, value) in values.iter_mut().enumerate() {
                *value = one(start + item * step + place * size)?;
            }
            Ok(values)
        }).collect()
    }

    /// Each mesh of the scene and where it is.
    fn meshes(&self) -> Result<Vec<(usize, Pose)>> {
        let nodes = list(&self.json["nodes"]);
        let scene = &self.json["scenes"][number(&self.json["scene"]).unwrap_or(0)];
        let tops: Vec<usize> = if scene.is_null() { (0..nodes.len()).collect() } else { list(&scene["nodes"]).iter().filter_map(number).collect() };
        let mut open: Vec<(usize, Pose)> = tops.into_iter().rev().map(|top| (top, Pose::NONE)).collect();
        let mut meshes = Vec::new();
        let mut seen = HashSet::new();
        while let Some((place, above)) = open.pop() {
            ensure!(seen.insert(place), "node {place} is in the scene twice");
            let node = nodes.get(place).with_context(|| format!("there is no node {place}"))?;
            let pose = above.then(&Pose::of(node));
            if let Some(mesh) = number(&node["mesh"]) {
                // a mesh that bends is where its bones are, wherever its node is
                meshes.push((mesh, if node["skin"].is_null() { pose } else { Pose::NONE }));
            }
            open.extend(list(&node["children"]).iter().rev().filter_map(number).map(|child| (child, pose)));
        }
        Ok(meshes)
    }

    pub fn shapes(&self) -> Result<Vec<Shape>> {
        let mut shapes = Vec::new();
        let mut seen = HashSet::new();
        for (number, pose) in self.meshes()? {
            let mesh = &self.json["meshes"][number];
            let name = mesh["name"].as_str().map_or_else(|| format!("mesh {number}"), String::from);
            ensure!(seen.insert(number), "{name} is in the scene twice (a linked copy). Delete one of them");
            for (place, primitive) in list(&mesh["primitives"]).iter().enumerate() {
                let name = format!("{name}, part {place}");
                shapes.push(self.shape(primitive, &pose, name.clone()).context(name)?);
            }
        }
        Ok(shapes)
    }

    fn shape(&self, primitive: &Value, pose: &Pose, name: String) -> Result<Shape> {
        const TRIANGLES: u64 = 4;
        ensure!(primitive["mode"].as_u64().unwrap_or(TRIANGLES) == TRIANGLES, "this consists of lines or points, not of triangles");
        let attribute = |name: &str| number(&primitive["attributes"][name]);
        let positions = self.values(attribute("POSITION").context("this has no vertices")?)?;
        let corners = self.values::<1>(number(&primitive["indices"]).context("this has no list of its triangles")?)?;
        ensure!(corners.len() % 3 == 0 && corners.iter().all(|[corner]| *corner < positions.len() as f64), "its triangles have vertices that are not there");
        let normals = attribute("NORMAL").map(|accessor| self.values(accessor)).transpose()?.unwrap_or_default();
        let uvs = attribute("TEXCOORD_0").map(|accessor| self.values::<2>(accessor)).transpose()?.unwrap_or_default();
        let standing = pose.for_normals();
        let place = &primitive["extras"]["nyxara"];
        let material = number(&primitive["material"]).map(|material| &self.json["materials"][material]["name"]);
        Ok(Shape {
            name,
            place: number(&place["drawable"]).zip(number(&place["geometry"])),
            material: material.and_then(Value::as_str).map(String::from),
            positions: positions.into_iter().map(|position| back(pose.point(position))).collect(),
            normals: normals.into_iter().map(|normal| unit(back(mix(&standing, normal))).unwrap_or_default()).collect(),
            uvs: uvs.into_iter().map(|uv| uv.map(|number| number as f32)).collect(),
            indices: corners.into_iter().map(|[corner]| corner as u32).collect(),
        })
    }

    /// The bones of each skeleton.
    pub fn skins(&self) -> Vec<Vec<Joint<'_>>> {
        let joint = |place: usize| {
            let node = &self.json["nodes"][place];
            Joint {
                name: node["name"].as_str().unwrap_or(""),
                translation: numbers(&node["translation"]).unwrap_or([0.0; 3]),
                scale: numbers(&node["scale"]).unwrap_or([1.0; 3]),
            }
        };
        list(&self.json["skins"]).iter().map(|skin| list(&skin["joints"]).iter().filter_map(number).map(joint).collect()).collect()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::modeledit::reader::*;
    use serde_json::json;

    #[test]
    fn nodes_turn_stretch_and_move() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        // a quarter turn around y takes x to -z
        let turned = Pose::of(&json!({ "translation": [1.0, 0.0, 0.0], "scale": [2.0, 2.0, 2.0], "rotation": [0.0, 1.0, 0.0, 1.0] }));
        assert!(near(turned.point([1.0, 0.0, 0.0]), [1.0, 0.0, -2.0]) && near(turned.point([0.0, 1.0, 1.0]), [3.0, 2.0, 0.0]));
        let matrix = Pose::of(&json!({ "matrix": [0, 0, -2, 0, 0, 2, 0, 0, 2, 0, 0, 0, 1, 0, 0, 1] }));
        assert!((0..3).all(|axis| near(turned.axes[axis], matrix.axes[axis])) && turned.middle == matrix.middle);
        // the inner node comes first
        let twice = turned.then(&Pose::of(&json!({ "translation": [0.0, 0.0, 1.0] })));
        assert!(near(twice.point([1.0, 0.0, 0.0]), [3.0, 0.0, -2.0]));
        let flat = Pose::of(&json!({ "scale": [2.0, 4.0, -1.0] })).for_normals();
        assert_eq!([flat[0][0], flat[1][1], flat[2][2]], [0.5, 0.25, -1.0]);
        assert_eq!(Pose::of(&json!({ "scale": [0.0, 1.0, 1.0] })).for_normals(), Pose::NONE.axes);
    }

    #[test]
    fn numbers_of_all_kinds() {
        let data: Vec<u8> = [&1.5f32.to_le_bytes()[..], &[255, 0, 128, 0], &(-32768i16).to_le_bytes(), &16384i16.to_le_bytes(), &70000u32.to_le_bytes()].concat();
        let accessor = |offset: usize, kind: u32, count: usize, name: &str, part: bool| json!({ "bufferView": 0, "byteOffset": offset, "componentType": kind, "count": count, "type": name, "normalized": part });
        let json = json!({
            "bufferViews": [{ "buffer": 0, "byteOffset": 0 }, { "buffer": 0, "byteOffset": 4, "byteStride": 2 }],
            "accessors": [
                accessor(0, 5126, 1, "SCALAR", false), accessor(4, 5121, 1, "VEC2", true), accessor(8, 5122, 1, "VEC2", true), accessor(12, 5125, 1, "SCALAR", false),
                { "bufferView": 1, "componentType": 5121, "count": 2, "type": "SCALAR" }, accessor(12, 5125, 2, "SCALAR", false),
            ],
        });
        let given = Given { json, data: &data };
        assert_eq!((given.values::<1>(0).unwrap(), given.values::<2>(1).unwrap()), (vec![[1.5]], vec![[1.0, 0.0]]));
        assert_eq!(given.values::<2>(2).unwrap(), [[-1.0, 16384.0 / 32767.0]]);
        assert_eq!((given.values::<1>(3).unwrap(), given.values::<1>(4).unwrap()), (vec![[70000.0]], vec![[255.0], [128.0]]));
        // cut off, another kind of list, no list
        assert!(given.values::<1>(5).is_err() && given.values::<3>(1).is_err() && given.values::<1>(9).is_err());
    }
}
