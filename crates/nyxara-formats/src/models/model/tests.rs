use nyxara_core::hash::name64;
use nyxara_core::resource::making::floats;
use nyxara_formats::models::model::*;
use nyxara_formats::models::model::making::{bytes, file, one, square, Making, Model, Shape};
use nyxara_formats::models::model::search::LEVELS;
use nyxara_formats::models::model::vertices::*;
use serde_json::{json, Value};

/// A bone that is `x` metres to the right of the middle of the model.
fn bone(name: &str, hash: u32, parent: Option<usize>, x: f32) -> Bone {
    let mut bone = Bone { name: name.into(), parent, translation: [x, 0.0, 0.0], ..Bone::unknown(hash) };
    bone.inverse_bind[12] = -x;
    bone
}

fn triangle(shader: usize) -> Geometry {
    Geometry { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![0, 1, 2], shader, ..Default::default() }
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|item| item["name"].as_str().unwrap()).collect()
}

/// The JSON and the numbers of a glTF file without pictures.
fn gltf(drawables: &[Drawable]) -> (Value, Vec<u8>) {
    let glb = glb("it", drawables, &mut |_| None).unwrap();
    let (json, data) = gltf::parts(&glb);
    (json, data.to_vec())
}

fn numbers(json: &Value, data: &[u8], accessor: &Value) -> Vec<f32> {
    let accessor = &json["accessors"][accessor.as_u64().unwrap() as usize];
    let view = &json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    let [at, length] = ["byteOffset", "byteLength"].map(|key| view[key].as_u64().unwrap() as usize);
    nyxara_core::resource::values(&data[at..at + length]).collect()
}

#[test]
fn a_shape_becomes_a_gltf_file() {
    let (contents, first) = file(&[one(square())], &[]);
    let drawables = drawables(&contents, first).unwrap();
    assert_eq!(drawables.len(), 1);
    let shape = &drawables[0].geometries[0];
    assert_eq!(shape.indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!((shape.positions[0], shape.positions[3]), ([-1.0; 3], [-1.0, 0.0, 0.0]));
    assert_eq!(shape.uvs.as_ref().unwrap()[1], [1000.0 / 8192.0, -2000.0 / 8192.0]);
    assert!(shape.normals.iter().all(|normal| normal[2] > 0.999) && shape.joints.is_empty());

    let (json, data) = gltf(&drawables);
    let primitive = &json["meshes"][0]["primitives"][0];
    assert_eq!((&primitive["extras"]["nyxara"], &json["materials"][0]["name"]), (&json!({ "drawable": 0, "geometry": 0 }), &json!("drawable0_shader0")));
    // up is y now
    let positions = numbers(&json, &data, &primitive["attributes"]["POSITION"]);
    assert_eq!((&positions[..3], &positions[9..]), (&[-1.0, -1.0, 1.0][..], &[-1.0, 0.0, 0.0][..]));
    let normal = &numbers(&json, &data, &primitive["attributes"]["NORMAL"])[..3];
    assert!(normal[1] > 0.999);
    let accessor = &json["accessors"][primitive["attributes"]["POSITION"].as_u64().unwrap() as usize];
    assert_eq!((&accessor["count"], &accessor["min"][1]), (&json!(4), &json!(-1.0)));
    assert!(glb("it", &[Drawable::default()], &mut |_| None).is_err());
    assert!(nyxara_formats::models::model::drawables(&contents, contents.len() + 1).is_err() && nyxara_formats::models::model::drawables(&[], 0).unwrap().is_empty());
}

/// The starts of a meshlet's lists are given modulo 65,536, and a triangle cannot have a vertex that is not in its list.
#[test]
fn meshlets_follow_each_other() {
    let columns = vec![(0, 12, 0x06, floats(&[0.0; 3 * 200]))];
    let many = (0..700).map(|_| ((0..100).collect(), vec![[0, 1, 99]; 100])).collect();
    let (contents, first) = file(&[one(Shape { columns: columns.clone(), meshlets: many, ..Default::default() })], &[]);
    let shape = &drawables(&contents, first).unwrap()[0].geometries[0];
    assert_eq!((shape.indices.len(), &shape.indices[shape.indices.len() - 3..], shape.positions.len()), (210_000, &[0, 1, 99][..], 100));
    let wrong = vec![(vec![5, 6, 7], vec![[0, 1, 3]])];
    let (contents, first) = file(&[one(Shape { columns, meshlets: wrong, ..Default::default() })], &[]);
    assert!(drawables(&contents, first).is_err());
}

#[test]
fn positions_in_any_order() {
    for (axes, position) in [([2, 1, 0], [23.0, 2.0, 11.0]), ([2, 0, 1], [2.0, 23.0, 11.0]), ([0, 1, 2], [11.0, 2.0, 23.0])] {
        let grid = Grid { start: [1.0, 2.0, 3.0], step: [0.5, 0.25, 4.0], axes };
        assert_eq!(grid.position([20, 0, 5]), position);
        assert_eq!([grid.number(0, 11.0), grid.number(2, 0.0), grid.number(2, 1e9)], [(20, true), (0, false), (0xFFFF, false)]);
    }
    let numbers = [0x12_3456, 0xAB_CDEF, 0x7654];
    assert_eq!((split(pack(numbers)), pack(numbers)), (numbers, [0xEF, 0x56, 0x34, 0x12, 0xCD, 0xAB, 0x54, 0x76]));
    let mut grid = Grid { start: [0.0; 3], step: [1.0; 3], axes: [0, 1, 2] };
    grid.fit(2, -2.0, 2.0);
    grid.fit(1, 5.0, 5.0);
    assert_eq!((grid.number(2, 2.0), grid.value(2, 0), grid.number(1, 5.0)), ((0xFFFF, true), -2.0, (0, true)));
}

#[test]
fn normals_in_any_form() {
    let read = |size: u8, format: u8, contents: Vec<u8>| {
        let mut shape = square();
        shape.columns[1] = (4, size, format, contents);
        let (contents, first) = file(&[one(shape)], &[]);
        drawables(&contents, first).unwrap().remove(0).geometries.remove(0).normals
    };
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|axis| (a[axis] - b[axis]).abs() < 0.01);
    let ways = [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, 0.0, -0.8], [-0.48, 0.64, 0.6]];
    for (form, old) in [(SQUARE, 1 << 31), (SQUARE, 0x7F12_0000), (THREE_TENS, 0xC000_0000)] {
        let words = ways.map(|way| normal_word(form, old, way).unwrap());
        // the other bits stay
        assert!(words.iter().all(|word| word >> 30 == old >> 30), "{words:x?}");
        let normals = read(form.0, form.1, bytes(words.map(u32::to_le_bytes)));
        assert!(normals.iter().zip(ways).all(|(normal, way)| near(*normal, way)), "{form:?}: {normals:?}");
    }
    assert_eq!(read(12, 0x06, floats(&[0.0, 3.0, 4.0].repeat(4)))[0], [0.0, 0.6, 0.8]);
    // none, and an unknown form: the shape is still there
    assert!(read(0, 0, Vec::new()).is_empty() && read(2, 0x39, vec![0; 8]).is_empty());
    assert_eq!((fold([0.0, 0.0, -1.0]), fold([0.0, 0.0, 1.0]), normal_word(EIGHT_BYTES, 0, ways[0])), ([1.0, 1.0], [0.0, 0.0], None));
}

#[test]
fn bones_and_what_follows_them() {
    let mut shape = square();
    shape.columns.push((16, 4, 0x1C, [[255, 0, 0, 0], [128, 127, 0, 0], [255, 0, 0, 0], [255, 0, 0, 0]].concat()));
    // the 7 has no weight
    shape.columns.push((20, 4, 0x1E, [[0, 0, 0, 0], [2, 1, 0, 0], [2, 7, 0, 0], [0, 0, 0, 0]].concat()));
    let mut making = one(shape);
    making.bones = vec![bone("root", 11, None, 0.0), bone("arm", 33, Some(0), 1.0)];
    making.models[0].hashes = Some(vec![11, 22, 33]);
    let (contents, first) = file(&[making.clone()], &[]);
    let read = drawables(&contents, first).unwrap();
    // the model's list has a bone more than the skeleton
    let bones: Vec<_> = read[0].bones.iter().map(|bone| (bone.name.as_str(), bone.hash, bone.parent)).collect();
    assert_eq!(bones, [("root", 11, None), ("arm", 33, Some(0)), ("", 22, None)]);
    let shape = &read[0].geometries[0];
    assert_eq!((shape.joints[1], shape.weights[1], shape.joints[2]), ([1, 2, 0, 0, 0, 0, 0, 0], [128, 127, 0, 0, 0, 0, 0, 0], [1, 0, 0, 0, 0, 0, 0, 0]));

    let (json, data) = gltf(&read);
    assert_eq!(names(&json["nodes"]), ["root", "arm", "00000016", "it_0_skeleton", "it_0_skinned"]);
    assert_eq!([&json["nodes"][0]["children"], &json["nodes"][3]["children"], &json["scenes"][0]["nodes"], &json["skins"][0]["joints"]], [&json!([1]), &json!([0, 2]), &json!([3, 4]), &json!([0, 1, 2])]);
    let attributes = &json["meshes"][0]["primitives"][0]["attributes"];
    assert!(attributes["JOINTS_0"].is_u64() && attributes["WEIGHTS_0"].is_u64() && attributes["JOINTS_1"].is_null() && json["nodes"][4]["skin"] == 0);
    let matrices = numbers(&json, &data, &json["skins"][0]["inverseBindMatrices"]);
    assert_eq!(matrices[16..32], [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0]);

    // without the list, the numbers are the skeleton's own; the 2 is one too many, and the shape stays stiff
    making.models[0].hashes = None;
    let (contents, first) = file(&[making.clone()], &[]);
    let read = drawables(&contents, first).unwrap();
    assert!(read[0].bones.len() == 2 && read[0].geometries[0].joints.is_empty());
    making.bones.push(bone("hand", 44, Some(1), 2.0));
    let (contents, first) = file(&[making.clone()], &[]);
    assert_eq!(drawables(&contents, first).unwrap()[0].geometries[0].joints[1], [2, 1, 0, 0, 0, 0, 0, 0]);
    // no skeleton at all
    making.bones.clear();
    let (contents, first) = file(&[making], &[]);
    assert!(drawables(&contents, first).unwrap()[0].geometries[0].joints.is_empty());
}

/// The blades of a fan: their places count from the bone that they hang on.
#[test]
fn a_shape_that_does_not_bend_hangs_on_its_bone() {
    let mut making = one(square());
    making.bones = vec![bone("root", 11, None, 0.0), bone("blade", 22, Some(0), 4.0)];
    // a quarter turn: what is right of the bone is before the model
    making.bones[1].inverse_bind = [0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0];
    making.models[0].holder = Some(1);
    let (contents, first) = file(&[making.clone()], &[]);
    let mut read = drawables(&contents, first).unwrap();
    let before = read[0].geometries[0].clone();
    assert!(before.holder == Some(1) && before.joints.is_empty() && before.positions[0] == [-1.0; 3]);
    hang(&mut read);
    let shape = &read[0].geometries[0];
    assert_eq!((shape.positions[0], shape.joints[3], shape.weights[3], shape.holder), ([5.0, -1.0, -1.0], [1, 0, 0, 0, 0, 0, 0, 0], [255, 0, 0, 0, 0, 0, 0, 0], None));
    let normal = shape.normals[0];
    assert!(normal[2] > 0.999 && gltf(&read).0["nodes"][3]["skin"] == 0);
    let after = shape.positions.clone();
    hang(&mut read);
    assert_eq!(read[0].geometries[0].positions, after, "once is enough");
    // a bone that is not there
    making.models[0].holder = Some(2);
    let (contents, first) = file(&[making], &[]);
    assert_eq!(drawables(&contents, first).unwrap()[0].geometries[0].holder, None);
}

#[test]
fn turned_bones_stand_the_same_in_gltf() {
    let mut turned = bone("", 1, None, 0.0);
    // x leads to z, y to x and z to y; the fourth row means nothing
    turned.inverse_bind = [0.0, 0.0, 1.0, 9.0, 1.0, 0.0, 0.0, 9.0, 0.0, 1.0, 0.0, 9.0, 4.0, 5.0, 6.0, 9.0];
    (turned.translation, turned.rotation, turned.scale) = ([1.0, 2.0, 3.0], [0.1, 0.2, 0.3, 0.9], [1.0, 2.0, 3.0]);
    let (json, data) = gltf(&[Drawable { bones: vec![turned], geometries: vec![triangle(0)], ..Default::default() }]);
    let node = &json["nodes"][1];
    assert_eq!([&node["name"], &node["translation"], &node["scale"]], [&json!("00000001"), &json!([1.0, 3.0, -2.0]), &json!([1.0, 3.0, 2.0])]);
    let matrix = numbers(&json, &data, &json["skins"][0]["inverseBindMatrices"]);
    assert_eq!(matrix, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 4.0, 6.0, -5.0, 1.0]);
}

#[test]
fn shaders_and_their_textures() {
    const LAYER: u32 = 0x3463_94EA;
    let making = |shaders: Vec<(u32, Vec<(u32, u64)>)>| Making { shaders, ..one(square()) };
    let (colours, normals, first_normals, shine) = (0xC8E8_C282, 0x1E77_BF4C, 0x84C6_9350, 0xC6F4_6E79);
    let group = vec![
        (7, vec![(colours, 1), (normals, 2)]), (8, vec![(colours, NO_TEXTURE), (shine, 1)]), (9, vec![(normals, NO_TEXTURE), (LAYER, 3), (first_normals, 4)]), (10, Vec::new()),
    ];
    // the second drawable has no shaders of its own
    let (contents, first) = file(&[making(group), making(Vec::new())], &[100, 200]);
    let drawables = drawables(&contents, first).unwrap();
    for drawable in &drawables {
        assert_eq!(drawable.diffuse, [Some(1), Some(NO_TEXTURE), Some(3), None]);
        assert_eq!(drawable.bump, [Some(2), None, Some(4), None]);
    }
    assert_eq!(shader_names(&contents, first).unwrap(), [[7, 8, 9, 10], [7, 8, 9, 10]]);
    assert_eq!(shader_textures(&contents, first).unwrap()[1], [vec![(colours, 1), (normals, 2)], vec![(shine, 1)], vec![(LAYER, 3), (first_normals, 4)], Vec::new()]);
    assert_eq!(maps(&contents, first).unwrap(), [(1, vec![colours, shine]), (2, vec![normals]), (3, vec![LAYER]), (4, vec![first_normals])]);
    assert_eq!((members(&contents, first), member_names(&contents, first)), (vec![(100, 0), (200, 1)], vec![100, 200]));
    let (contents, first) = file(&[one(square())], &[]);
    assert!(members(&contents, first).is_empty() && member_names(&contents, first).is_empty());
}

/// The game's files say of each shader when it is drawn, and from that comes how.
#[test]
fn how_surfaces_are_drawn() {
    let passes = [(0x00, drawn::SOLID), (0x01, drawn::SOLID), (0x08, drawn::HOLES), (0x02, drawn::SHEER), (0x40, drawn::SHEER), (0x04, drawn::LAID), (0x06, drawn::LAID), (0x10, drawn::UNSEEN), (0x20, drawn::UNSEEN)];
    for (passes, how) in passes {
        assert_eq!(shaders::Shader { name: 7, passes, ..Default::default() }.drawn(), how, "{passes:02x}");
    }
    // where wipers go is marked as something one can see through, but it is only a mask
    for name in [0xBD71_BDBF, 0xFC34_F08B] {
        assert_eq!(shaders::Shader { name, passes: 0x02, ..Default::default() }.drawn(), drawn::UNSEEN);
    }
    let (mut contents, first) = file(&[Making { shaders: vec![(0x1234_5678, Vec::new())], ..one(square()) }], &[]);
    let at = contents.windows(4).position(|four| four == 0x1234_5678u32.to_le_bytes()).unwrap();
    contents[at + 0x3C] = 0x04;
    assert_eq!(drawables(&contents, first).unwrap()[0].clear, [drawn::LAID]);
}

/// A neon sign has a picture of its light and one of which of it is lit. A clip moves the latter, which has places of its own.
#[test]
fn the_light_of_a_sign() {
    let [light, animated, scrolling] = ["EmissiveTex", "EmissiveAnimatedTexture", "EmissiveScrollingTexture"].map(nyxara_core::hash::joaat);
    let glow = |name: &str, textures: &[(u32, u64)]| shaders::Shader { name: nyxara_core::hash::joaat(name), textures: textures.iter().map(|&(what, hash)| (what, Some(hash))).collect(), passes: 1 }.glow();
    assert_eq!(glow("standard", &[(animated, 6)]), None);
    assert_eq!(glow("standard", &[(light, 5)]), Some(Glow { light: 5, lit: None, set: 0 }));
    assert_eq!(glow("standard_emissive_layer", &[(light, 5)]), Some(Glow { light: 5, lit: None, set: 1 }));
    assert_eq!(glow("standard_emissive_animated", &[(light, 5), (animated, 6)]), Some(Glow { light: 5, lit: Some(6), set: 1 }));
    assert_eq!(glow("a floor", &[(light, 5), (animated, 6), (scrolling, 7)]), Some(Glow { light: 5, lit: Some(7), set: 2 }));

    let mut sign = triangle(0);
    sign.sheets[0] = vec![[0.25, 0.5]; sign.positions.len()];
    let drawable = Drawable { geometries: vec![sign, triangle(1)], diffuse: vec![None; 2], glows: vec![Some(Glow { light: 5, lit: Some(6), set: 1 })], ..Default::default() };
    let file = |shown: bool| gltf::parts(&gltf::glb_with("it", &[drawable.clone()], &mut |_| None, &Extras { shown, ..Default::default() }).unwrap()).0;
    let (window, saved) = (file(true), file(false));
    assert_eq!(window["materials"][0]["extras"]["nyxara"]["glow"], json!({ "light": "0000000000000005", "lit": "0000000000000006" }));
    let places = |file: &Value, shape: usize| file["meshes"][0]["primitives"][shape]["attributes"]["TEXCOORD_1"].is_u64();
    assert_eq!((places(&window, 0), places(&window, 1), window["materials"][1]["extras"].is_null()), (true, false, true));
    assert!(!places(&saved, 0) && saved["materials"][0]["extras"].is_null(), "only the window needs it");
}

/// The files of things that break have them a second time, as they look then, and coarse shapes that are never drawn.
#[test]
fn what_a_whole_object_does_not_show() {
    let drawn = [0xFF01, 0xFF01, 0, 0];
    let more = |passes: [u32; 4], state: Option<&'static str>| Making { shaders: Vec::new(), passes, state, ..one(square()) };
    let all = [Making { passes: drawn, ..one(square()) }, more(drawn, Some("damaged")), more([0; 4], None), more(drawn, None)];
    let (contents, first) = file(&all, &[1, 2, 3, 4]);
    let mut drawables = drawables(&contents, first).unwrap();
    // the last is a part like any other, such as a wheel
    assert_eq!(drawables.iter().map(|drawable| drawable.spare).collect::<Vec<_>>(), [false, true, true, false]);
    whole(&mut drawables);
    assert_eq!(drawables.iter().map(|drawable| drawable.geometries.len()).collect::<Vec<_>>(), [1, 0, 0, 1]);
    // what has shaders of its own is an object of its own
    let (contents, first) = file(&[one(square()), Making { state: Some("damaged"), ..one(square()) }], &[1, 2]);
    assert!(nyxara_formats::models::model::drawables(&contents, first).unwrap().iter().all(|drawable| !drawable.spare));
}

#[test]
fn what_is_not_solid_in_a_file() {
    let shapes = (0..7).map(triangle).collect();
    let mut drawable = Drawable { geometries: shapes, diffuse: vec![Some(5), Some(5), Some(5), Some(5), None, None, None], ..Default::default() };
    drawable.clear = vec![drawn::SOLID, drawn::HOLES, drawn::SHEER, drawn::LAID, drawn::UNSEEN, drawn::SHEER, drawn::LAID];
    let (json, _) = gltf::parts(&gltf::glb("it", &[drawable], &mut |_| Some(vec![1; 3])).unwrap());
    let of = |number: usize| &json["materials"][number];
    let colour = |number: usize| &of(number)["pbrMetallicRoughness"]["baseColorFactor"];
    let modes: Vec<&str> = (0..7).map(|number| of(number)["alphaMode"].as_str().unwrap_or("none")).collect();
    assert_eq!(modes, ["none", "MASK", "BLEND", "BLEND", "MASK", "BLEND", "BLEND"]);
    let laid: Vec<bool> = (0..7).map(|number| of(number)["extras"]["nyxara"]["laid"] == true).collect();
    assert_eq!(laid, [false, false, false, true, false, false, true]);
    // what has a picture keeps its colours; without one, glass is dark and clear, and what only lies there cannot be seen
    assert!((0..4).all(|number| colour(number).is_null()));
    assert_eq!((colour(4), colour(5)[3].as_f64().map(|there| there as f32), colour(6)), (&json!([0.0, 0.0, 0.0, 0.0]), Some(PANE[3]), &json!([0.0, 0.0, 0.0, 0.0])));
    // the shape that is never shown is still there, for when the file is taken back
    assert_eq!(json["meshes"][0]["primitives"].as_array().unwrap().len(), 7);
}

#[test]
fn sets_of_vertices_are_points() {
    let (mut contents, first) = file(&[one(square())], &[]);
    // the first buffer in the file is that of the vertices; its address goes into a list
    let buffer = search(&Resource::new(&contents, first))[0].models[0].geometries[0].1.vertices;
    use nyxara_core::resource::making::Put;
    contents.put_address(0x20, buffer);
    contents.put_address(0x10, 0x20);
    contents.put(0x18, 1u16.to_le_bytes());
    let sets = vertex_sets(&contents, first).unwrap();
    assert_eq!((sets.len(), sets[0].geometries[0].positions.len()), (1, 4));
    let (json, _) = gltf(&sets);
    let primitive = &json["meshes"][0]["primitives"][0];
    assert!(primitive["mode"] == 0 && primitive["indices"].is_null() && primitive["material"].is_null());
    assert!(vertex_sets(&vec![0; 0x40], 0x40).is_err());
}

/// Each shape has a material of its own, named after its shader, and pictures are in the file only once.
#[test]
fn materials_and_their_pictures() {
    let mut drawable = Drawable { geometries: vec![triangle(1), triangle(1), triangle(0), triangle(3), triangle(9)], ..Default::default() };
    drawable.diffuse = vec![Some(5), Some(6), Some(5), Some(NO_TEXTURE)];
    drawable.bump = vec![Some(5), None];
    drawable.clear = vec![0, 2, 0, 2];
    drawable.shine = vec![None, Some(6)];
    let finish = Finish { colour: [0.25, 0.5, 0.0, 1.0], metal: 0.5, rough: 0.25 };
    drawable.finish = vec![None, Some(finish), None, Some(finish)];
    let mut asked = Vec::new();
    let glb = gltf::glb("it", &[drawable], &mut |texture| {
        asked.push(texture);
        (texture != NO_TEXTURE).then(|| vec![texture as u8; 3])
    }).unwrap();
    let (json, data) = gltf::parts(&glb);
    assert_eq!(names(&json["materials"]), ["drawable0_shader1", "drawable0_shader1_1", "drawable0_shader0", "drawable0_shader3"]);
    let used: Vec<&Value> = json["meshes"][0]["primitives"].as_array().unwrap().iter().map(|primitive| &primitive["material"]).collect();
    assert_eq!(used, [&json!(0), &json!(1), &json!(2), &json!(3), &Value::Null]);
    let surface = |number: usize| &json["materials"][number]["pbrMetallicRoughness"];
    // one picture for its colours and for how it shines
    assert_eq!((&surface(0)["baseColorTexture"], &surface(0)["metallicFactor"], &json["materials"][0]["alphaMode"]), (&surface(0)["metallicRoughnessTexture"], &json!(1.0), &json!("BLEND")));
    assert!(json["materials"][2]["normalTexture"].is_object() && surface(2)["roughnessFactor"] == 0.8 && json["materials"][2]["alphaMode"].is_null());
    // what it is made of besides its pictures; a picture with how it shines says that better
    assert_eq!((&surface(3)["baseColorFactor"], &json["materials"][3]["alphaMode"]), (&json!([0.25, 0.5, 0.0, 1.0]), &json!("BLEND")));
    assert_eq!((&surface(3)["metallicFactor"], &surface(3)["roughnessFactor"], &surface(0)["baseColorFactor"]), (&json!(0.5), &json!(0.25), &json!([0.25, 0.5, 0.0, 1.0])));
    // as colours and as normals, a picture can be another one
    assert_eq!((json["images"].as_array().unwrap().len(), asked), (3, vec![6, 5, 5, NO_TEXTURE]));
    let view = &json["bufferViews"][json["images"][0]["bufferView"].as_u64().unwrap() as usize];
    assert_eq!(data[view["byteOffset"].as_u64().unwrap() as usize..][..3], [6; 3]);
}

/// The game leaves out the third number of a normal. Other programs need it; Nyxara's own window works it out itself.
#[test]
fn normals_are_upright_for_other_programs() {
    let drawable = Drawable { geometries: vec![triangle(0)], diffuse: vec![None], bump: vec![Some(5)], ..Default::default() };
    let down = nyxara_formats::picture::quick_png(1, 1, &[128, 218, 0, 255]).unwrap();
    for (shown, pixel) in [(false, [128, 37, 217, 255]), (true, [128, 218, 0, 255])] {
        let glb = gltf::glb_with("it", std::slice::from_ref(&drawable), &mut |_| Some(down.clone()), &Extras { shown, ..Extras::default() }).unwrap();
        let (json, data) = gltf::parts(&glb);
        assert_eq!(json["asset"]["extras"]["normals"] == "up", !shown);
        let view = &json["bufferViews"][json["images"][0]["bufferView"].as_u64().unwrap() as usize];
        let [start, length] = ["byteOffset", "byteLength"].map(|name| view[name].as_u64().unwrap() as usize);
        assert_eq!(nyxara_formats::picture::Picture::read(&data[start..start + length]).unwrap().bytes, pixel);
    }
}

/// Everything a file can have: all sets of places in pictures, regions, surfaces with more to them, forms and movement.
#[test]
fn a_file_with_everything() {
    let mut shape = triangle(0);
    // a vertex that is there twice, and is one when they are welded
    shape.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    shape.indices = vec![0, 1, 2, 3, 4, 5];
    shape.normals = vec![[0.0, 0.0, 1.0]; 6];
    shape.uvs = Some(shape.positions.iter().map(|place| [place[0], 1.0 - place[1]]).collect());
    shape.sheets[1] = vec![[0.5, 0.5]; 6];
    shape.marks = vec![[1, 2, 3, 4]; 6];
    shape.regions = vec![[7, 0]; 6];
    shape.joints = vec![[1, 0, 0, 0, 0, 0, 0, 0]; 6];
    shape.weights = vec![[255, 0, 0, 0, 0, 0, 0, 0]; 6];
    shape.morphs = vec![Morph { name: "smile".into(), moves: vec![(4, [0.0, 0.0, 2.0])] }];
    let more = More { coat: [1.0, 0.1], sheen: Some(([1.0, 0.0, 0.0], 0.5)), gloss: Some(0.4), brushed: [0.5, 0.0], shimmer: 0.3, through: 0.9, glow: Some(([1.0; 3], 4.0)) };
    let drawable = Drawable { geometries: vec![shape.clone()], diffuse: vec![None], more: vec![Some(more)], bones: vec![bone("root", 1, None, 0.0), bone("arm", 2, Some(0), 1.0)], ..Default::default() };
    let turn = |bone: u32, turns: Vec<[f32; 4]>| BoneMove { bone, turns: Some(turns), places: None };
    let still = [0.0, 0.0, 0.0, 1.0];
    let moves = [Move {
        name: "wave".into(), times: vec![0.0, 0.5, 1.0], forms: vec![vec![0.0], vec![0.5], vec![1.0]],
        bones: vec![turn(2, vec![still, [0.0, 1.0, 0.0, 0.0], still]), turn(99, vec![still; 3]), BoneMove { bone: 0, turns: None, places: Some(vec![[1.0; 3]; 3]) }],
    }];
    let glb = gltf::glb_with("it", std::slice::from_ref(&drawable), &mut |_| None, &Extras { all: true, weld: true, moves: &moves, ..Extras::default() }).unwrap();
    let (json, data) = gltf::parts(&glb);
    let accessor = |number: &Value| &json["accessors"][number.as_u64().unwrap() as usize];
    let primitive = &json["meshes"][0]["primitives"][0];
    let attributes: Vec<&String> = primitive["attributes"].as_object().unwrap().keys().collect();
    for name in ["TANGENT", "TEXCOORD_0", "TEXCOORD_1", "_MARK", "_REGION", "JOINTS_0"] { assert!(attributes.iter().any(|one| *one == name), "{name} in {attributes:?}"); }
    assert_eq!((&accessor(&primitive["attributes"]["POSITION"])["count"], &accessor(&primitive["indices"])["count"]), (&json!(4), &json!(6)));
    // the picture's x goes along x, and its y is on the left of that
    let view = &json["bufferViews"][accessor(&primitive["attributes"]["TANGENT"])["bufferView"].as_u64().unwrap() as usize];
    let floats: Vec<f32> = nyxara_core::resource::values(&data[view["byteOffset"].as_u64().unwrap() as usize..][..16]).collect();
    assert_eq!(floats, [1.0, 0.0, 0.0, 1.0]);
    let form = accessor(&primitive["targets"][0]["POSITION"]);
    assert_eq!((&form["sparse"]["count"], &form["max"], &json["meshes"][0]["extras"]["targetNames"]), (&json!(1), &json!([0.0, 2.0, 0.0]), &json!(["smile"])));
    assert_eq!((json["extensionsUsed"].as_array().unwrap().len(), &json["materials"][0]["emissiveFactor"]), (7, &json!([1.0, 1.0, 1.0])));

    // the arm turns, the whole stays at another place with one picture, and the form changes; the bone that is not there is left out
    let animation = &json["animations"][0];
    let paths: Vec<(&str, &str)> = animation["channels"].as_array().unwrap().iter().map(|channel| {
        (json["nodes"][channel["target"]["node"].as_u64().unwrap() as usize]["name"].as_str().unwrap(), channel["target"]["path"].as_str().unwrap())
    }).collect();
    assert_eq!(paths, [("arm", "rotation"), ("it_0_skeleton", "translation"), ("it_0_skinned", "weights")]);
    assert_eq!([0, 1, 2].map(|at| accessor(&animation["samplers"][at]["input"])["count"].clone()), [json!(3), json!(1), json!(3)]);

    // what comes on top of another movement: next to no turn for bones that are turned at rest
    let quarter = [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
    let bones: Vec<Bone> = (1..=6).map(|hash| Bone { rotation: quarter, ..bone(&format!("bone{hash}"), hash, None, 3.0) }).collect();
    let body = Drawable { bones, ..drawable.clone() };
    let turned_first = |first: [f32; 4]| {
        let moves = [Move { name: "effort".into(), times: vec![0.0, 0.5], forms: Vec::new(), bones: (1..=6).map(|bone| BoneMove { bone, turns: Some(vec![first; 2]), places: Some(vec![[1.0, 0.0, 0.0]; 2]) }).collect() }];
        let glb = gltf::glb_with("it", std::slice::from_ref(&body), &mut |_| None, &Extras { moves: &moves, ..Extras::default() }).unwrap();
        let (json, data) = gltf::parts(&glb);
        let of = |at: usize| numbers(&json, data, &json["animations"][0]["samplers"][at]["output"]);
        (of(0), of(1))
    };
    let rest = [0.0, quarter[2], 0.0, quarter[3]];
    let near = |is: &[f32], wanted: &[f32]| is.len() == wanted.len() && is.iter().zip(wanted).all(|(one, other)| (one - other).abs() < 1e-5);
    let (turns, places) = turned_first(still);
    assert!(near(&turns, &rest) && near(&places, &[4.0, 0.0, 0.0]), "{turns:?} {places:?}");
    let (turns, places) = turned_first(rest);
    assert!(near(&turns, &rest) && near(&places, &[1.0, 0.0, 0.0]), "a pose of its own stays: {turns:?} {places:?}");

    // without anything asked for, a file has what it always had
    let (plain, _) = gltf(std::slice::from_ref(&drawable));
    assert!(plain["animations"].is_null() && plain["extensionsUsed"].is_null() && plain["meshes"][0]["primitives"][0]["attributes"]["TANGENT"].is_null());
}

#[test]
fn a_scene_has_each_model_once() {
    let model = |shader: usize| vec![Drawable { geometries: vec![triangle(shader)], diffuse: vec![Some(5), Some(6)], ..Default::default() }];
    let placed = |model: usize, name: &str, x: f32| Placed { model, name: name.into(), place: [x, 0.0, 2.0], turn: [0.0, 0.0, 1.0, 0.0], scale: [2.0, 3.0] };
    let models = [("tree".to_string(), model(0)), ("rock".to_string(), model(1))];
    // the two pictures are the same, so there is one
    let glb = scene(&models, &[placed(0, "a", 1.0), placed(1, "b", 2.0), placed(0, "c", 3.0), placed(7, "none", 0.0)], &mut |_| Some(vec![1, 2, 3])).unwrap();
    let (json, _) = gltf::parts(&glb);
    let list = |name: &str| json[name].as_array().unwrap().len();
    assert_eq!((list("meshes"), list("images"), json["scenes"][0]["nodes"].as_array().unwrap().len()), (2, 1, 3));
    let root = |number: usize| &json["nodes"][json["scenes"][0]["nodes"][number].as_u64().unwrap() as usize];
    assert_eq!((&root(2)["name"], &root(2)["translation"], &root(2)["rotation"], &root(2)["scale"]), (&json!("c"), &json!([3.0, 2.0, -0.0]), &json!([0.0, 1.0, -0.0, 0.0]), &json!([2.0, 3.0, 2.0])));
    let mesh = |number: usize| &json["nodes"][root(number)["children"][0].as_u64().unwrap() as usize]["mesh"];
    assert!(mesh(0) == mesh(2) && mesh(0) != mesh(1) && root(0)["children"] != root(2)["children"]);
}

fn part(name: &str, bones: Vec<Bone>, joints: [u16; 8]) -> Drawable {
    let shape = Geometry { joints: vec![joints; 3], weights: vec![[128, 127, 0, 0, 0, 0, 0, 0]; 3], ..triangle(0) };
    Drawable { geometries: vec![shape], diffuse: vec![None], bones, name: name.into(), ..Default::default() }
}

fn family(drawable: &Drawable) -> Vec<(u32, Option<usize>)> {
    drawable.bones.iter().map(|bone| (bone.hash, bone.parent)).collect()
}

#[test]
fn parts_of_a_person_get_one_skeleton() {
    let skeleton = || vec![bone("root", 1, None, 0.0), bone("arm", 2, Some(0), 1.0)];
    // the first part names a bone that only the second one has
    let shirt = part("shirt", vec![bone("", 2, None, 0.0), bone("", 4, None, 0.0)], [1, 0, 9, 0, 0, 0, 0, 0]);
    let face = part("face", vec![bone("jaw", 3, None, 5.0), bone("lip", 4, Some(0), 6.0), bone("", 1, None, 0.0)], [1, 2, 0, 0, 0, 0, 0, 0]);
    let joined = join(skeleton(), vec![shirt, face]).unwrap();
    assert_eq!(family(&joined[0]), [(1, None), (2, Some(0)), (4, Some(3)), (3, None)]);
    assert_eq!((joined[0].bones[2].translation, joined[1].bones.len(), joined[2].bones.len()), ([6.0, 0.0, 0.0], 0, 0));
    // the jaw hangs on nothing, so what follows it or the lip follows the root; the 9 has no weight and stays
    assert_eq!([joined[1].geometries[0].joints[0], joined[2].geometries[0].joints[0]], [[0, 1, 9, 0, 0, 0, 0, 0], [0; 8]]);

    let (json, _) = gltf(&joined);
    assert_eq!(names(&json["nodes"]), ["root", "arm", "lip", "jaw", "it_0_skeleton", "shirt_skinned", "face_skinned"]);
    assert_eq!((json["skins"].as_array().unwrap().len(), &json["nodes"][5]["skin"], &json["nodes"][6]["skin"]), (1, &json!(0), &json!(0)));
    assert!(join(skeleton(), vec![part("", vec![bone("", 2, None, 0.0)], [1; 8])]).is_err());
}

#[test]
fn the_face_hangs_on_the_head() {
    let skeleton = vec![bone("root", 1, None, 0.0), bone("head", FACE_ROOT.1, Some(0), 1.0)];
    let eyes = part("eyes", vec![bone("face", FACE_ROOT.0, None, 0.0), bone("eye", 5, Some(0), 2.0)], [1, 0, 0, 0, 0, 0, 0, 0]);
    let bones = &join(skeleton, vec![eyes]).unwrap()[0].bones;
    assert_eq!(bones.iter().map(|bone| bone.parent).collect::<Vec<_>>(), [None, Some(0), Some(1), Some(2)]);
    assert_eq!([bones[2].inverse_bind[12], bones[3].inverse_bind[12]], [-1.0, -3.0]);
}

/// Clothes can have several skeletons, and each of their bones counts from the bone of the body that it names.
#[test]
fn bones_of_clothes_hang_on_those_of_the_body() {
    let cloth = |name: &str, hash: u32, parent: Option<usize>, under: u32, x: f32| Bone { under, ..bone(name, hash, parent, x) };
    let mut making = one(square());
    making.bones = vec![cloth("hem", 10, None, 2, 0.5), cloth("hem_low", 11, Some(0), 2, 0.75)];
    // what names no bone of a body is none of clothes
    making.others = vec![vec![cloth("sleeve", 20, None, 3, 0.25), cloth("cuff", 21, Some(0), 3, 0.5)], vec![bone("odd", 30, None, 0.0)]];
    let (contents, first) = file(&[making], &[]);
    let read = drawables(&contents, first).unwrap();
    assert_eq!(read[0].bones.iter().map(|bone| (&bone.name[..], bone.parent, bone.under)).collect::<Vec<_>>(), [("hem", None, 2), ("hem_low", Some(0), 2), ("sleeve", None, 3), ("cuff", Some(2), 3)]);
    let body = vec![bone("root", 1, None, 0.0), bone("hips", 2, Some(0), 1.0), bone("arm", 3, Some(0), 3.0)];
    let bones = &join(body, read).unwrap()[0].bones;
    let hang: Vec<(&str, Option<usize>, f32)> = bones[3..].iter().map(|bone| (&bone.name[..], bone.parent, bone.inverse_bind[12])).collect();
    assert_eq!(hang, [("hem", Some(1), -1.5), ("hem_low", Some(3), -1.75), ("sleeve", Some(2), -3.25), ("cuff", Some(5), -3.5)]);
}

/// A bone cannot get a parent that hangs on the bone itself.
#[test]
fn bones_do_not_go_in_circles() {
    let one = part("one", vec![bone("", 4, None, 0.0), bone("c", 6, Some(0), 1.0)], [0; 8]);
    let two = part("two", vec![bone("c", 6, None, 1.0), bone("x", 4, Some(0), 2.0)], [0; 8]);
    assert_eq!(family(&join(vec![bone("root", 1, None, 0.0)], vec![one, two]).unwrap()[0]), [(1, None), (4, None), (6, Some(1))]);
}

#[test]
fn colours_of_people() {
    let mentions = |texture: &str| [[0; 8], name64(texture).to_le_bytes()].concat();
    let colours = name64("shirt_mr1_000_regular_c0_000_ab");
    for (name, other) in [("a.rpf/shirt_mr1_000_regular_full+hi.zdd", "muv_id"), ("shirt_mr1_000_regular_cull_00+lo.zdd", "nm"), ("shirt_mr1_000_regular_full.zdd", "muv_nm")] {
        let contents = mentions(&format!("shirt_mr1_000_regular_c0_000_{other}"));
        assert_eq!((part_albedo(name, &contents), part_albedo(name, &contents[1..])), (Some(colours), None));
    }
    assert_eq!((part_albedo("shirt_full.zdd", &mentions("trousers_c0_000_nm")), part_albedo("full.zdd", &mentions("_c0_000_nm"))), (None, None));
    assert_eq!((face_albedos("x/head_mr1_cull+hi.zdd")[0], face_albedos("hand_mr1.zdd").len()), (name64("head_mr1_c0_000_ab"), 0));

    // part, colours, normals, two more
    let hand = name64("hand_mr1_000_nude_cull");
    let rows = [[5, 7, 0, 0, 0], [name64("foot"), 1, 2, 0, 0], [hand, 0, 3, 0, 0], [hand, 10, 11, 0, 0], [hand, 20, 21, 0, 0]];
    let kits = bytes(rows.concat().into_iter().map(u64::to_le_bytes));
    let with = |normals: u64| kit_albedo(&kits, "x.rpf/hand_mr1_000_nude_cull+hi.zdd", &normals.to_le_bytes());
    assert_eq!([with(21), with(99), with(3)], [Some(20), Some(10), Some(10)]);
    assert_eq!(kit_albedo(&kits, "head.zdd", &2u64.to_le_bytes()), None);
}

#[test]
fn a_cube_in_place_of_hair() {
    let cube = |size: f32, corners: usize, indices: usize| {
        let corner = |number: usize| [0, 1, 2].map(|axis| if number >> axis & 1 == 0 { -size } else { size });
        is_stand_in_box(&Drawable { geometries: vec![Geometry { positions: (0..corners).map(corner).collect(), indices: vec![0; indices], ..Default::default() }], ..Default::default() })
    };
    assert_eq!([cube(0.25, 24, 36), cube(0.250_000_03, 24, 36), cube(0.2, 24, 36), cube(0.25, 8, 36), cube(0.25, 24, 3)], [true, true, false, false, false]);
}

#[test]
fn a_model_without_a_list_of_shaders() {
    let making = Making { models: vec![Model { shapes: vec![square(), Shape { shader: 1, ..square() }], ..Default::default() }], shaders: vec![(1, Vec::new()), (2, Vec::new())], ..Default::default() };
    let (contents, first) = file(&[making], &[]);
    let shaders = |contents: &[u8]| drawables(contents, first).unwrap()[0].geometries.iter().map(|geometry| geometry.shader).collect::<Vec<_>>();
    assert_eq!(shaders(&contents), [0, 1]);
    let model = search(&Resource::new(&contents, first))[0].models[0].at;
    let mut without = contents;
    without[model + 0x20..model + 0x28].fill(0);
    assert_eq!(shaders(&without), [0, 0]);
}

/// The list for the next but one level is where a drawable 16 bytes further on would have its finest one.
#[test]
fn coarser_levels_are_no_drawables() {
    use nyxara_core::resource::making::Put;
    let (mut contents, first) = file(&[Making { bounds: [0.0; 12], ..one(square()) }], &[]);
    let at = search(&Resource::new(&contents, first))[0].at;
    let finest = Resource::new(&contents, first).near(at + LEVELS[0]).unwrap();
    LEVELS.iter().for_each(|level| contents.put_address(at + level, finest));
    assert_eq!(drawables(&contents, first).unwrap().len(), 1);
}

/// Every model of the game: its triangles have vertices that are there, its buffers have the length that their contents
/// need, and its normals point away from its faces.
#[test]
#[ignore = "needs NYXARA_GAME_DIR"]
fn models_of_the_game() {
    use rayon::prelude::*;
    use std::sync::Mutex;
    let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
    let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(10);
    #[derive(Default)]
    struct Seen {
        files: usize,
        geometries: usize,
        lengths: std::collections::BTreeMap<String, usize>,
        ways: std::collections::BTreeMap<Form, [usize; 2]>,
        failed: Vec<String>,
    }
    let seen = Mutex::new(Seen::default());
    for archive in ctx.archives(&folder).unwrap() {
        let entries: Vec<_> = archive.entries.iter().filter(|entry| entry.kind.is_some_and(|kind| [2, 3, 4].contains(&kind)) && entry.first > 0).step_by(step).collect();
        entries.par_iter().for_each(|entry| {
            let Ok(contents) = archive.read(&ctx.exe, entry) else { return };
            let first = entry.first as usize;
            let read = drawables(&contents, first);
            let file = Resource::new(&contents, first);
            let mut lengths = Vec::new();
            for (_, buffers) in search(&file).iter().flat_map(|found| &found.models).flat_map(|model| &model.geometries) {
                let at = file.far(buffers.meshlets + 0x18).unwrap();
                let [triangles, vertices] = file.get::<[u32; 2]>(at + 4).unwrap().map(|count| count as usize);
                let before = 12 + 16 * file.get::<u16>(at).unwrap() as usize + 4 * triangles;
                let length = meshlets::length(&file, buffers.meshlets).unwrap();
                let form = Vertices::read(&file, buffers.vertices).map(|vertices| vertices.form(NORMAL)).unwrap_or_default();
                let kind = if length == before + (2 * vertices).next_multiple_of(4) { "short".into() } else if length == before + 4 * vertices { "long".into() } else { format!("{:+}", length as i64 - (before + 2 * vertices) as i64) };
                lengths.push((kind, form));
            }
            let mut seen = seen.lock().unwrap();
            seen.files += 1;
            for (kind, _) in &lengths {
                *seen.lengths.entry(kind.clone()).or_default() += 1;
            }
            match read {
                Err(error) => seen.failed.push(format!("{}/{}: {error:#}", archive.label, ctx.name(entry))),
                Ok(drawables) => for (geometry, (_, form)) in drawables.iter().flat_map(|drawable| &drawable.geometries).zip(&lengths) {
                    seen.geometries += 1;
                    if geometry.normals.is_empty() {
                        continue;
                    }
                    let ways = seen.ways.entry(*form).or_default();
                    for face in geometry.indices.chunks_exact(3).step_by(50) {
                        let [a, b, c] = [0, 1, 2].map(|corner| geometry.positions[face[corner] as usize]);
                        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|axis| b[axis] - a[axis]), std::array::from_fn(|axis| c[axis] - a[axis]));
                        let out = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                        let same: f32 = geometry.normals[face[0] as usize].iter().zip(out).map(|(a, b)| a * b).sum();
                        ways[usize::from(same < 0.0)] += 1;
                    }
                },
            }
        });
    }
    let seen = seen.into_inner().unwrap();
    println!("{} files, {} geometries, lengths {:?}, normals along and against the faces {:?}", seen.files, seen.geometries, seen.lengths, seen.ways);
    assert!(seen.failed.is_empty(), "{} failed: {:#?}", seen.failed.len(), &seen.failed[..seen.failed.len().min(20)]);
    assert!(seen.files > 0 && seen.ways.values().all(|[along, against]| along + against < 1000 || *against * 20 < *along));
}
