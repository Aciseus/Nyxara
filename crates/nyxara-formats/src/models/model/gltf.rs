//! Writes glTF files, in the form where everything is in one file (`.glb`). In the game z is up, in glTF y is.
//!
//! What `modeledit.rs` needs to find its way back: each primitive has the numbers of its drawable and its geometry in its
//! `extras`, and as some programs drop these, the names of the materials have them too.

mod extras;
mod lines;

pub use extras::{BoneMove, Extras, Move, Placed};
pub use lines::lines;

use nyxara_core::error::{ensure, Context, Result};
use nyxara_formats::models::model::vertices::bounds;
use nyxara_formats::models::model::{drawn, Bone, Drawable, Geometry};
use nyxara_formats::picture::{png_file, Picture};
use png::ColorType;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// The numbers that glTF has for the kinds of numbers and for what a part of the data is.
const BYTES: u32 = 5121;
const SHORTS: u32 = 5123;
const WORDS: u32 = 5125;
const FLOATS: u32 = 5126;
const VERTICES: u32 = 34962;
const TRIANGLES: u32 = 34963;

/// The colour of glass and water without a picture, and how much of what is behind it they hide.
pub const PANE: [f32; 4] = [0.05, 0.06, 0.07, 0.4];

/// Looks up the PNG file of a texture.
pub type Pictures<'a> = &'a mut dyn FnMut(u64) -> Option<Vec<u8>>;

/// Turns the game's axes into those of glTF.
pub fn turned([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, z, -y]
}

/// The name of the material that a geometry gets; None if it has no shader. Each has its own even if they share a shader,
/// as Blender would make one shape out of them.
pub fn material_name(drawable: &Drawable, number: usize, geometry: usize) -> Option<String> {
    let shader = drawable.geometries[geometry].shader;
    let taken = drawable.geometries[..geometry].iter().any(|other| other.shader == shader && !other.positions.is_empty());
    let more = if taken { format!("_{geometry}") } else { String::new() };
    (shader < drawable.diffuse.len()).then(|| format!("drawable{number}_shader{shader}{more}"))
}

/// The name of a bone's node: its hash if nothing else is known.
pub fn bone_name(bone: &Bone) -> String {
    if bone.name.is_empty() { format!("{:08x}", bone.hash) } else { bone.name.clone() }
}

/// A picture of the game's normals as other programs want it. In the game's, green says how far a normal leans down the picture;
/// glTF and Blender want how far it leans up, and would show every dent as a bump. If the third number of each normal is left out,
/// which is when there is no blue at all, it is worked out too.
pub fn upright(png: &[u8]) -> Option<Vec<u8>> {
    let picture = Picture::read(png).ok()?;
    let mut pixels = picture.rgba();
    let flat = pixels.chunks_exact(4).all(|pixel| pixel[2] == 0);
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[1] = 255 - pixel[1];
        if flat {
            let [x, y] = [pixel[0], pixel[1]].map(|number| f32::from(number) / 127.5 - 1.0);
            let depth = (1.0 - x * x - y * y).max(0.0).sqrt();
            pixel[2] = ((depth + 1.0) * 127.5).round() as u8;
        }
    }
    png_file(picture.width, picture.height, ColorType::Rgba, &pixels).ok()
}

/// A list in the file's JSON. Its items are known by their number.
#[derive(Default)]
struct List(Vec<Value>);

impl List {
    fn add(&mut self, item: Value) -> usize {
        self.0.push(item);
        self.0.len() - 1
    }
}

#[derive(Default)]
struct Writer {
    data: Vec<u8>,
    views: List,
    accessors: List,
    images: List,
    textures: List,
    materials: List,
    meshes: List,
    nodes: List,
    skins: List,
    /// The nodes that hang on no other.
    roots: Vec<usize>,
    /// The texture that a picture became, by its hash and by whether it is one of normals.
    known: HashMap<(u64, bool), Option<usize>>,
    /// The texture of each picture's bytes, by a hash of them: two textures of the game can have the same picture. One of colours
    /// and one of normals stay apart, as some programs keep with a picture which of the two it is.
    same: HashMap<u64, Vec<(usize, usize)>>,
    animations: List,
    /// The nodes of bones, by the hashes of their names. 0 is the one above all of them.
    bones: HashMap<u32, usize>,
    /// The nodes whose shapes have other forms, each with the number of its drawable.
    changing: Vec<(usize, usize)>,
    all: bool,
    weld: bool,
    shown: bool,
}

/// The extensions that the materials use.
fn used(materials: &[Value]) -> std::collections::BTreeSet<&str> {
    materials.iter().filter_map(|material| material["extensions"].as_object()).flat_map(|all| all.keys().map(String::as_str)).collect()
}

impl Writer {
    /// Adds a part of the data. What it is for only matters for vertices and triangles.
    fn view(&mut self, bytes: impl IntoIterator<Item = u8>, target: Option<u32>) -> usize {
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        let start = self.data.len();
        self.data.extend(bytes);
        let mut view = json!({ "buffer": 0, "byteOffset": start, "byteLength": self.data.len() - start });
        if let Some(target) = target {
            view["target"] = target.into();
        }
        self.views.add(view)
    }

    /// Adds floats, `N` to an item.
    fn floats<const N: usize>(&mut self, items: impl ExactSizeIterator<Item = [f32; N]>, kind: &str, target: Option<u32>) -> usize {
        let count = items.len();
        let view = self.view(items.flatten().flat_map(f32::to_le_bytes), target);
        self.accessors.add(json!({ "bufferView": view, "componentType": FLOATS, "count": count, "type": kind }))
    }

    fn picture(&mut self, hash: u64, normals: bool, pictures: Pictures) -> Option<usize> {
        if let Some(known) = self.known.get(&(hash, normals)) {
            return *known;
        }
        let texture = pictures(hash).map(|png| {
            let png = if normals && !self.shown { upright(&png).unwrap_or(png) } else { png };
            let sum = {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut hasher = DefaultHasher::new();
                (normals, &png).hash(&mut hasher);
                hasher.finish()
            };
            let bytes_of = |view: &Value| { let at = |name: &str| view[name].as_u64().unwrap_or(0) as usize; at("byteOffset")..at("byteOffset") + at("byteLength") };
            if let Some((_, texture)) = self.same.get(&sum).into_iter().flatten().find(|(view, _)| self.data.get(bytes_of(&self.views.0[*view])) == Some(&png[..])) {
                return *texture;
            }
            let view = self.view(png, None);
            let image = self.images.add(json!({ "name": format!("{hash:016x}"), "bufferView": view, "mimeType": "image/png" }));
            let texture = self.textures.add(json!({ "source": image, "sampler": 0 }));
            self.same.entry(sum).or_default().push((view, texture));
            texture
        });
        self.known.insert((hash, normals), texture);
        texture
    }

    /// How a shader looks, still without a name.
    fn look(&mut self, drawable: &Drawable, shader: usize, pictures: Pictures) -> Value {
        let map = |maps: &[Option<u64>]| maps.get(shader).copied().flatten();
        let clear = drawable.clear.get(shader).copied().unwrap_or(drawn::SOLID);
        if clear == drawn::UNSEEN {
            // the shape stays in the file, so that one that was changed elsewhere can be taken back, but no program shows it
            return json!({ "alphaMode": "MASK", "alphaCutoff": 0.5, "pbrMetallicRoughness": { "baseColorFactor": [0.0, 0.0, 0.0, 0.0], "metallicFactor": 0.0 } });
        }
        let mut surface = json!({ "metallicFactor": 0.0, "roughnessFactor": 0.8 });
        let mut look = json!({ "doubleSided": true });
        if let Some(colours) = map(&drawable.diffuse).and_then(|hash| self.picture(hash, false, &mut *pictures)) {
            surface["baseColorTexture"] = json!({ "index": colours });
        }
        if let Some(normals) = map(&drawable.bump).and_then(|hash| self.picture(hash, true, &mut *pictures)) {
            look["normalTexture"] = json!({ "index": normals });
        }
        if let Some(shine) = map(&drawable.shine).and_then(|hash| self.picture(hash, false, pictures)) {
            surface["metallicRoughnessTexture"] = json!({ "index": shine });
            // the picture says it all
            surface["metallicFactor"] = 1.0.into();
            surface["roughnessFactor"] = 1.0.into();
        }
        if let Some(finish) = drawable.finish.get(shader).copied().flatten() {
            surface["baseColorFactor"] = json!(finish.colour);
            if surface["metallicRoughnessTexture"].is_null() {
                surface["metallicFactor"] = finish.metal.into();
                surface["roughnessFactor"] = finish.rough.into();
            }
        }
        // without a picture nothing says how much one sees through it
        let bare = surface["baseColorTexture"].is_null() && surface["baseColorFactor"].is_null();
        match clear {
            drawn::HOLES => {
                look["alphaMode"] = "MASK".into();
                look["alphaCutoff"] = 0.5.into();
            }
            drawn::SHEER => {
                look["alphaMode"] = "BLEND".into();
                if bare {
                    surface["baseColorFactor"] = json!(PANE);
                    surface["roughnessFactor"] = 0.05.into();
                }
            }
            drawn::LAID => {
                look["alphaMode"] = "BLEND".into();
                look["extras"] = json!({ "nyxara": { "laid": true } });
                // it only changes the relief of what is below
                if bare { surface["baseColorFactor"] = json!([0.0, 0.0, 0.0, 0.0]); }
            }
            _ => {}
        }
        look["pbrMetallicRoughness"] = surface;
        // the window lights it when a clip moves it
        if let Some(glow) = drawable.glows.get(shader).copied().flatten().filter(|_| self.shown) {
            look["extras"]["nyxara"]["glow"] = json!({ "light": format!("{:016x}", glow.light), "lit": glow.lit.map(|hash| format!("{hash:016x}")) });
        }
        if let Some(more) = drawable.more.get(shader).copied().flatten().filter(|_| self.all) {
            let extensions = extras::extensions(&more);
            if !extensions.is_empty() { look["extensions"] = extensions.into(); }
            if let Some((colour, _)) = more.glow { look["emissiveFactor"] = json!(colour); }
        }
        look
    }

    /// A geometry as a primitive. `sets` is how many times four bones each vertex can follow, 0 for a shape that does not bend.
    fn primitive(&mut self, geometry: &Geometry, sets: usize) -> Value {
        let count = geometry.positions.len();
        let mut attributes = Map::new();
        let mut set = |name: String, accessor: usize| attributes.insert(name, accessor.into());

        let turn = |list: &[[f32; 3]]| list.iter().copied().map(turned).collect::<Vec<_>>();
        let positions = turn(&geometry.positions);
        let [low, high] = bounds(&positions);
        let accessor = self.floats(positions.into_iter(), "VEC3", Some(VERTICES));
        self.accessors.0[accessor]["min"] = json!(low);
        self.accessors.0[accessor]["max"] = json!(high);
        set("POSITION".into(), accessor);
        if geometry.normals.len() == count {
            set("NORMAL".into(), self.floats(turn(&geometry.normals).into_iter(), "VEC3", Some(VERTICES)));
        }
        if let Some(uvs) = &geometry.uvs {
            set("TEXCOORD_0".into(), self.floats(uvs.iter().copied(), "VEC2", Some(VERTICES)));
        }
        if geometry.tints.len() == count {
            set("COLOR_0".into(), self.floats(geometry.tints.iter().copied(), "VEC3", Some(VERTICES)));
        }
        for number in 0..sets {
            let four = 4 * number..4 * number + 4;
            let joints = self.view(geometry.joints.iter().flat_map(|joints| &joints[four.clone()]).flat_map(|joint| joint.to_le_bytes()), Some(VERTICES));
            set(format!("JOINTS_{number}"), self.accessors.add(json!({ "bufferView": joints, "componentType": SHORTS, "count": count, "type": "VEC4" })));
            let weights = self.view(geometry.weights.iter().flat_map(|weights| &weights[four.clone()]).copied(), Some(VERTICES));
            set(format!("WEIGHTS_{number}"), self.accessors.add(json!({ "bufferView": weights, "componentType": BYTES, "normalized": true, "count": count, "type": "VEC4" })));
        }
        if self.all { self.all_of(geometry, &mut attributes); }
        if geometry.indices.is_empty() {
            // points
            return json!({ "attributes": attributes, "mode": 0 });
        }
        let indices = self.view(geometry.indices.iter().flat_map(|index| index.to_le_bytes()), Some(TRIANGLES));
        let indices = self.accessors.add(json!({ "bufferView": indices, "componentType": WORDS, "count": geometry.indices.len(), "type": "SCALAR" }));
        let mut made = json!({ "attributes": attributes, "indices": indices });
        if !geometry.morphs.is_empty() { made["targets"] = self.forms(geometry).into(); }
        made
    }

    /// Adds a node with a mesh. One that bends has the last skin there is.
    /// `forms` are the names of the other forms that its shapes have.
    fn mesh(&mut self, name: &str, primitives: Vec<Value>, bends: bool, forms: &[&str], number: usize) {
        if primitives.is_empty() {
            return;
        }
        let mut mesh = json!({ "name": name, "primitives": primitives });
        if !forms.is_empty() {
            mesh["weights"] = json!(vec![0.0; forms.len()]);
            mesh["extras"] = json!({ "targetNames": forms });
        }
        let mesh = self.meshes.add(mesh);
        let mut node = json!({ "name": name, "mesh": mesh });
        if bends {
            node["skin"] = (self.skins.0.len() - 1).into();
        }
        let node = self.nodes.add(node);
        self.roots.push(node);
        if !forms.is_empty() { self.changing.push((node, number)); }
    }

    /// Adds a node for each bone, all under one more, and a skin of them.
    fn skeleton(&mut self, name: &str, bones: &[Bone]) {
        let first = self.nodes.0.len();
        let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        for (place, bone) in bones.iter().enumerate() {
            children.entry(bone.parent).or_default().push(first + place);
        }
        for (place, bone) in bones.iter().enumerate() {
            let ([x, y, z, w], [wide, deep, high]) = (bone.rotation, bone.scale);
            let axis = turned([x, y, z]);
            let mut node = json!({
                "name": bone_name(bone),
                "translation": turned(bone.translation),
                "rotation": [axis[0], axis[1], axis[2], w],
                "scale": [wide, high, deep],
                "extras": { "bone": bone.hash },
            });
            if let Some(children) = children.get(&Some(place)) {
                node["children"] = json!(children);
            }
            self.nodes.add(node);
        }
        let top = self.nodes.add(json!({ "name": format!("{name}_skeleton"), "children": children.remove(&None).unwrap_or_default() }));
        self.roots.push(top);
        self.remember(bones, first, top);
        let matrices = self.floats(bones.iter().map(|bone| turned_matrix(&bone.inverse_bind)), "MAT4", None);
        self.skins.add(json!({ "name": name, "joints": (first..top).collect::<Vec<_>>(), "inverseBindMatrices": matrices, "skeleton": top }));
    }

    fn drawable(&mut self, name: &str, drawable: &Drawable, number: usize, pictures: Pictures) {
        let mut looks: HashMap<usize, Value> = HashMap::new();
        let (mut stiff, mut bent) = (Vec::new(), Vec::new());
        let bones = !drawable.bones.is_empty() || !self.skins.0.is_empty();
        // all shapes of a mesh have to have the same attributes for their bones
        let eight = drawable.geometries.iter().flat_map(|geometry| &geometry.weights).any(|weights| weights[4..] != [0; 4]);
        // all shapes of a mesh have to have the same forms, too: those that lack some are kept without any
        let most = drawable.geometries.iter().map(|geometry| &geometry.morphs).max_by_key(|morphs| morphs.len());
        let forms: Vec<&str> = most.into_iter().flatten().map(|morph| &morph.name[..]).collect();
        let same_forms = drawable.geometries.iter().all(|geometry| geometry.positions.is_empty() || geometry.morphs.len() == forms.len());
        let forms = if same_forms { &forms[..] } else { &[] };
        for (place, geometry) in drawable.geometries.iter().enumerate().filter(|(_, geometry)| !geometry.positions.is_empty()) {
            let welded = self.weld.then(|| extras::weld(geometry));
            let geometry = welded.as_ref().unwrap_or(geometry);
            let bends = bones && !geometry.joints.is_empty();
            let mut primitive = self.primitive(geometry, if bends { 1 + usize::from(eight) } else { 0 });
            if let Some(glow) = drawable.glows.get(geometry.shader).copied().flatten().filter(|_| self.shown) {
                if let Some(set) = glow.set.checked_sub(1).map(|set| &geometry.sheets[set]).filter(|set| set.len() == geometry.positions.len()) {
                    primitive["attributes"]["TEXCOORD_1"] = self.floats(set.iter().copied(), "VEC2", Some(VERTICES)).into();
                }
            }
            if !same_forms { primitive.as_object_mut().map(|primitive| primitive.remove("targets")); }
            primitive["extras"] = json!({ "nyxara": { "drawable": number, "geometry": place } });
            if let Some(name) = material_name(drawable, number, place) {
                let shader = geometry.shader;
                let mut look = looks.entry(shader).or_insert_with(|| self.look(drawable, shader, &mut *pictures)).clone();
                look["name"] = name.into();
                primitive["material"] = self.materials.add(look).into();
            }
            if bends { &mut bent } else { &mut stiff }.push(primitive);
        }
        self.mesh(name, stiff, false, forms, number);
        if !drawable.bones.is_empty() {
            self.skeleton(name, &drawable.bones);
        }
        self.mesh(&format!("{name}_skinned"), bent, true, forms, number);
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        ensure!(!self.meshes.0.is_empty(), "there is no shape in this file");
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        let mut file = json!({
            "asset": { "version": "2.0", "generator": concat!("nyxara ", env!("CARGO_PKG_VERSION")) },
            "scene": 0,
            "scenes": [{ "nodes": self.roots }],
            "buffers": [{ "byteLength": self.data.len() }],
        });
        if !self.shown {
            // the 3D view takes files of Nyxara without this for ones with the game's own normals, as all were before
            file["asset"]["extras"] = json!({ "normals": "up" });
        }
        if !self.textures.0.is_empty() {
            const REPEAT: u32 = 10497;
            file["samplers"] = json!([{ "wrapS": REPEAT, "wrapT": REPEAT }]);
        }
        let extensions = used(&self.materials.0);
        if !extensions.is_empty() { file["extensionsUsed"] = json!(extensions); }
        let lists = [
            ("animations", self.animations),
            ("nodes", self.nodes), ("meshes", self.meshes), ("skins", self.skins), ("materials", self.materials), ("textures", self.textures),
            ("images", self.images), ("accessors", self.accessors), ("bufferViews", self.views),
        ];
        // glTF has no empty lists
        for (name, list) in lists.into_iter().filter(|(_, list)| !list.0.is_empty()) {
            file[name] = Value::Array(list.0);
        }
        let mut text = serde_json::to_vec(&file)?;
        text.resize(text.len().next_multiple_of(4), b' ');

        let length = 28 + text.len() + self.data.len();
        let word = |number: usize| u32::try_from(number).map(u32::to_le_bytes).context("a glTF file cannot have more than 4 GB");
        let mut out = Vec::with_capacity(length);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend(word(length)?);
        for (kind, bytes) in [(b"JSON", text), (b"BIN\0", self.data)] {
            out.extend(word(bytes.len())?);
            out.extend(kind);
            out.extend(bytes);
        }
        Ok(out)
    }
}

/// A bone's matrix for glTF's axes, which are other ones on both of its sides, with a proper fourth row.
fn turned_matrix(matrix: &[f32; 16]) -> [f32; 16] {
    let column = |number: usize, sign: f32, last: f32| {
        let [x, y, z] = turned(std::array::from_fn(|row| matrix[4 * number + row])).map(|number| sign * number);
        [x, y, z, last]
    };
    let columns = [column(0, 1.0, 0.0), column(2, 1.0, 0.0), column(1, -1.0, 0.0), column(3, 1.0, 1.0)];
    std::array::from_fn(|at| columns[at / 4][at % 4])
}

/// The drawables as a glTF file.
pub fn glb(name: &str, drawables: &[Drawable], pictures: Pictures) -> Result<Vec<u8>> {
    glb_with(name, drawables, pictures, &Extras::default())
}

/// Many models as one glTF file, each at its places. A model that stands at several is in the file only once. They stand still.
pub fn scene(models: &[(String, Vec<Drawable>)], placed: &[Placed], pictures: Pictures) -> Result<Vec<u8>> {
    let mut writer = Writer { all: true, ..Writer::default() };
    let mut nodes: HashMap<usize, Vec<usize>> = HashMap::new();
    for one in placed {
        let Some((name, drawables)) = models.get(one.model) else { continue };
        let known = nodes.contains_key(&one.model);
        if !known {
            let before = std::mem::take(&mut writer.roots);
            for (number, drawable) in drawables.iter().enumerate() {
                let still = |geometry: &Geometry| Geometry { joints: Vec::new(), weights: Vec::new(), ..geometry.clone() };
                let still = Drawable { bones: Vec::new(), geometries: drawable.geometries.iter().map(still).collect(), ..drawable.clone() };
                writer.drawable(&if drawables.len() == 1 { name.clone() } else { format!("{name}_{number}") }, &still, number, &mut *pictures);
            }
            nodes.insert(one.model, std::mem::replace(&mut writer.roots, before));
        }
        let own = nodes[&one.model].clone();
        if !own.is_empty() { writer.place(&own, one, known); }
    }
    writer.finish()
}

/// The same with more in it.
pub fn glb_with(name: &str, drawables: &[Drawable], pictures: Pictures, extras: &Extras) -> Result<Vec<u8>> {
    let mut writer = Writer { all: extras.all, weld: extras.weld, shown: extras.shown, ..Writer::default() };
    for (number, drawable) in drawables.iter().enumerate() {
        let own = if drawable.name.is_empty() { format!("{name}_{number}") } else { drawable.name.clone() };
        writer.drawable(&own, drawable, number, &mut *pictures);
    }
    writer.animations(extras.moves, drawables);
    writer.finish()
}

/// The JSON of a glTF file and its data.
#[cfg(test)]
pub fn parts(file: &[u8]) -> (Value, &[u8]) {
    let word = |at: usize| nyxara_core::resource::value::<u32>(file, at).unwrap() as usize;
    let data = 20 + word(12);
    assert_eq!((&file[..4], word(4), word(8), &file[16..20], &file[data + 4..data + 8]), (&b"glTF"[..], 2, file.len(), &b"JSON"[..], &b"BIN\0"[..]));
    assert_eq!((data % 4, word(data), word(data) % 4), (0, file.len() - data - 8, 0));
    (serde_json::from_slice(&file[20..data]).unwrap(), &file[data + 8..])
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::model::gltf::*;

    #[test]
    fn normals_lean_up_and_get_their_depth() {
        let made = |pixels: &[u8]| Picture::read(&upright(&png_file(2, 1, ColorType::Rgba, pixels).unwrap()).unwrap()).unwrap().bytes;
        assert_eq!(made(&[128, 128, 0, 255, 128, 218, 0, 255]), [128, 127, 255, 255, 128, 37, 217, 255]);
        // depth that is there stays, and so does alpha
        assert_eq!(made(&[128, 0, 128, 7, 200, 255, 128, 255]), [128, 255, 128, 7, 200, 0, 128, 255]);
        assert!(upright(b"no picture").is_none());
    }
}
