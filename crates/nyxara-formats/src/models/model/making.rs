//! Makes files with models for tests.

use nyxara_core::resource::making::{floats, Put};
use nyxara_formats::models::model::Bone;
use nyxara_formats::models::model::vertices::{pack, Grid};

/// A file from the inside out: what something leads to is added before it.
#[derive(Default)]
struct Blocks {
    first: Vec<u8>,
    second: Vec<u8>,
}

impl Blocks {
    /// Adds a structure to the first block and tells where it is.
    fn add(&mut self, bytes: Vec<u8>) -> usize {
        let at = self.first.len();
        self.first.extend(bytes);
        self.first.resize(self.first.len().next_multiple_of(16), 0);
        at
    }

    fn list(&mut self, places: &[usize]) -> usize {
        let mut list = vec![0; 8 * places.len()];
        for (number, place) in places.iter().enumerate() {
            list.put_address(8 * number, *place);
        }
        self.add(list)
    }

    /// Adds a buffer with these contents.
    fn buffer(&mut self, contents: Vec<u8>, table: Option<usize>) -> usize {
        let mut buffer = vec![0; 0x48];
        buffer.put(8, (contents.len() as u32 / 4).to_le_bytes());
        // the upper bits of the width are not part of it
        buffer.put(0xC, 0x3004u16.to_le_bytes());
        buffer.put(0x18, (0x6000_0000 + self.second.len() as u64).to_le_bytes());
        if let Some(table) = table {
            buffer.put_address(0x40, table);
        }
        self.second.extend(contents);
        self.add(buffer)
    }
}

/// Column, size, format and contents.
pub type Column = (usize, u8, u8, Vec<u8>);

#[derive(Clone, Default)]
pub struct Shape {
    pub grid: Option<Grid>,
    pub columns: Vec<Column>,
    /// Vertices and triangles of each meshlet.
    pub meshlets: Vec<(Vec<u16>, Vec<[u32; 3]>)>,
    pub shader: u16,
}

#[derive(Clone, Default)]
pub struct Model {
    pub shapes: Vec<Shape>,
    /// The hashes of the bones that it counts in.
    pub hashes: Option<Vec<u32>>,
    /// The bone that it hangs on if it does not bend.
    pub holder: Option<u8>,
    /// The box of the model, and after it those of its shapes.
    pub boxes: Vec<[f32; 8]>,
}

#[derive(Clone, Default)]
pub struct Making {
    pub models: Vec<Model>,
    pub bones: Vec<Bone>,
    /// The bones of more skeletons.
    pub others: Vec<Vec<Bone>>,
    /// The name of each shader, and what its textures are for with their hashes.
    pub shaders: Vec<(u32, Vec<(u32, u64)>)>,
    /// Sphere and box.
    pub bounds: [f32; 12],
    /// When each level of detail is drawn.
    pub passes: [u32; 4],
    /// The name of what is there beside the whole object.
    pub state: Option<&'static str>,
}

/// The bytes of a list of numbers.
pub fn bytes<const N: usize>(numbers: impl IntoIterator<Item = [u8; N]>) -> Vec<u8> {
    numbers.into_iter().flatten().collect()
}

/// Four corners in two triangles, with everything that a shape can have: packed positions, normals of 10 bits, places in a
/// picture. The first corner is at -1, -1, -1.
pub fn square() -> Shape {
    let positions = [[0, 0, 0], [1000, 0, 0], [1000, 1000, 5000], [0, 1000, 10000]];
    // up, with bits that stand for something else
    let normal = 1u32 << 31 | 0x155 << 20 | 511 << 10 | 511;
    Shape {
        grid: Some(Grid { start: [-1.0; 3], step: [0.001, 0.001, 0.0001], axes: [0, 1, 2] }),
        columns: vec![
            (0, 8, 0x10, bytes(positions.map(pack))),
            (4, 4, 0x29, bytes([normal; 4].map(u32::to_le_bytes))),
            (28, 4, 0x26, bytes((0..4i16).flat_map(|number| [1000 * number, -2000 * number]).map(i16::to_le_bytes))),
        ],
        meshlets: vec![(vec![0, 1, 2, 3], vec![[0, 1, 2], [0, 2, 3]])],
        shader: 0,
    }
}

/// One shape in one model, with a shader without textures and boxes that fit.
pub fn one(shape: Shape) -> Making {
    Making {
        models: vec![Model { shapes: vec![shape], hashes: None, holder: Some(0), boxes: vec![[-1.0, -1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0]] }],
        shaders: vec![(7, Vec::new())],
        bounds: [-0.5, -0.5, -0.5, 0.9, -1.01, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ..Default::default()
    }
}

fn shape(blocks: &mut Blocks, shape: &Shape) -> usize {
    let mut data = vec![0; 0x80];
    if let Some(grid) = &shape.grid {
        grid.write(&mut data, 0);
        let order = [[2, 1, 0], [2, 0, 1], [0, 1, 2]].iter().position(|axes| *axes == grid.axes).unwrap() as u32;
        data.put(0x6C, order.to_le_bytes());
    }
    let mut table = vec![0; 0x138];
    for (column, size, format, contents) in &shape.columns {
        table.put(4 * column, (data.len() as u32).to_le_bytes());
        (table[0xD0 + column], table[0x104 + column]) = (*size, *format);
        data.extend(contents);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let table = blocks.add(table);
    let vertices = blocks.buffer(data, Some(table));

    let lists: Vec<u16> = shape.meshlets.iter().flat_map(|meshlet| &meshlet.0).copied().collect();
    let triangles: Vec<[u32; 3]> = shape.meshlets.iter().flat_map(|meshlet| &meshlet.1).copied().collect();
    let mut meshlets = bytes([shape.meshlets.len() as u32, triangles.len() as u32, lists.len() as u32].map(u32::to_le_bytes));
    let mut starts = [0u16; 2];
    for (vertices, triangles) in &shape.meshlets {
        let mut record = vec![0; 16];
        record.put(2, 0x3C00u16.to_le_bytes()); // a radius of 1
        record.put(4, starts[0].to_le_bytes());
        record.put(6, starts[1].to_le_bytes());
        meshlets.extend(record);
        starts = [starts[0].wrapping_add(vertices.len() as u16), starts[1].wrapping_add(triangles.len() as u16)];
    }
    meshlets.extend(bytes(triangles.iter().map(|[a, b, c]| (a | b << 7 | c << 14).to_le_bytes())));
    meshlets.extend(bytes(lists.iter().map(|vertex| vertex.to_le_bytes())));
    meshlets.resize(meshlets.len().next_multiple_of(4), 0);
    let meshlets = blocks.buffer(meshlets, None);
    let meshlets = blocks.list(&[meshlets]);

    let mut geometry = vec![0; 0x48];
    geometry.put_address(8, vertices);
    geometry.put_address(0x40, meshlets);
    blocks.add(geometry)
}

fn model(blocks: &mut Blocks, model: &Model) -> usize {
    let shapes: Vec<usize> = model.shapes.iter().map(|own| shape(blocks, own)).collect();
    let list = blocks.list(&shapes);
    let shaders = blocks.add(bytes(model.shapes.iter().map(|shape| shape.shader.to_le_bytes())));
    let boxes = blocks.add(floats(model.boxes.as_flattened()));
    let mut out = vec![0; 0x40];
    out.put_address(8, list);
    out.put(0x10, (shapes.len() as u16).to_le_bytes());
    out.put(0x36, (shapes.len() as u16).to_le_bytes());
    out.put_address(0x20, shaders);
    if !model.boxes.is_empty() {
        out.put_address(0x18, boxes);
    }
    if let Some(hashes) = &model.hashes {
        let list = blocks.add(bytes(hashes.iter().map(|hash| hash.to_le_bytes())));
        out.put(0x14, (hashes.len() as u16).to_le_bytes());
        out.put_address(0x28, list);
        out[0x31] = 5;
    }
    // of the first bit it is whether the model bends
    if let Some(holder) = model.holder { out[0x33] = holder; } else { out[0x31] |= 1; }
    blocks.add(out)
}

fn skeleton(blocks: &mut Blocks, bones: &[Bone]) -> usize {
    let mut list = Vec::new();
    for bone in bones {
        let name = blocks.add([bone.name.as_bytes(), &[0]].concat());
        let mut out = vec![0; 0x50];
        out.put(0, floats(&bone.rotation));
        out.put(0x10, floats(&bone.translation));
        out.put(0x1C, bone.hash.to_le_bytes());
        out.put(0x20, floats(&bone.scale));
        out.put(0x2C, bone.under.to_le_bytes());
        out.put_address(0x30, name);
        out.put(0x46, bone.parent.map_or(-1, |parent| parent as i16).to_le_bytes());
        list.extend(out);
    }
    let list = blocks.add(list);
    let matrices = blocks.add(bones.iter().flat_map(|bone| floats(&bone.inverse_bind)).collect());
    let mut skeleton = vec![0; 0x70];
    skeleton.put_address(0x28, list);
    skeleton.put_address(0x30, matrices);
    skeleton.put(0x6C, (bones.len() as u16).to_le_bytes());
    blocks.add(skeleton)
}

fn shaders(blocks: &mut Blocks, shaders: &[(u32, Vec<(u32, u64)>)]) -> usize {
    let mut list = Vec::new();
    for (name, textures) in shaders {
        let places: Vec<usize> = textures.iter().map(|(_, hash)| {
            let name = blocks.add([[0; 8], hash.to_le_bytes()].concat());
            let mut texture = vec![0; 0x38];
            texture.put_address(0x30, name);
            blocks.add(texture)
        }).collect();
        let places = blocks.list(&places);
        let mut values = vec![0, textures.len() as u8, 0, 0, 0, 0, 0, 0];
        for (number, (what, _)) in textures.iter().enumerate() {
            values.extend(bytes([*what, 4 * number as u32].map(u32::to_le_bytes)));
        }
        let values = blocks.add(values);
        let mut shader = vec![0; 0x40];
        shader.put(0, name.to_le_bytes());
        shader.put_address(0x10, places);
        shader.put_address(0x20, values);
        list.push(blocks.add(shader));
    }
    let shaders = blocks.list(&list);
    let mut group = vec![0; 0x20];
    group.put_address(0x10, shaders);
    group.put(0x18, (list.len() as u16).to_le_bytes());
    blocks.add(group)
}

fn drawable(blocks: &mut Blocks, making: &Making) -> usize {
    let models: Vec<usize> = making.models.iter().map(|own| model(blocks, own)).collect();
    let list = blocks.list(&models);
    let mut level = vec![0; 16];
    level.put_address(0, list);
    level.put(8, (models.len() as u16).to_le_bytes());
    let level = blocks.add(level);
    let state = making.state.map(|name| blocks.add([name.as_bytes(), &[0]].concat()));
    let mut out = vec![0; 0xD0];
    out.put(0x20, floats(&making.bounds));
    out.put(0x80, bytes(making.passes.map(u32::to_le_bytes)));
    if let Some(state) = state { out.put_address(0xC0, state); }
    out.put_address(0x50, level);
    if !making.bones.is_empty() {
        let skeleton = skeleton(blocks, &making.bones);
        out.put_address(0x18, skeleton);
    }
    if !making.others.is_empty() {
        let others: Vec<usize> = making.others.iter().map(|bones| skeleton(blocks, bones)).collect();
        out.put(0x9C, (others.len() as u16).to_le_bytes());
        let others = blocks.list(&others);
        out.put_address(0xA0, others);
    }
    if !making.shaders.is_empty() {
        let shaders = shaders(blocks, &making.shaders);
        out.put_address(0x10, shaders);
    }
    blocks.add(out)
}

/// A file with some drawables, and with names for them if there are any; and the length of its first block.
pub fn file(drawables: &[Making], names: &[u32]) -> (Vec<u8>, usize) {
    let mut blocks = Blocks::default();
    blocks.add(vec![0; 0x40]);
    let places: Vec<usize> = drawables.iter().map(|making| drawable(&mut blocks, making)).collect();
    if !names.is_empty() {
        let count = (names.len() as u16).to_le_bytes();
        let names = blocks.add(bytes(names.iter().map(|name| name.to_le_bytes())));
        let places = blocks.list(&places);
        blocks.first.put_address(0x20, names);
        blocks.first.put_address(0x30, places);
        blocks.first.put(0x28, count);
        blocks.first.put(0x38, count);
    }
    // the search looks at whole drawables only
    blocks.add(vec![0; 0x60]);
    let first = blocks.first.len();
    ([blocks.first, blocks.second].concat(), first)
}
