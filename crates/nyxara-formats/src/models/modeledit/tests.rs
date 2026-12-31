use nyxara_core::resource::{half, value, Resource};
use nyxara_formats::model::gltf::parts;
use nyxara_formats::model::making::{file, one, square, Making, Model, Shape as MakingShape};
use nyxara_formats::models::modeledit::*;
use serde_json::{json, Value};

fn game_file() -> (Vec<u8>, usize) {
    file(&[one(square())], &[])
}

/// The glTF file of a game's file, after a change to the drawables.
fn exported((contents, first): &(Vec<u8>, usize), change: impl FnOnce(&mut Vec<Drawable>)) -> Vec<u8> {
    let mut drawables = model::drawables(contents, *first).unwrap();
    change(&mut drawables);
    model::glb("it", &drawables, &mut |_| None).unwrap()
}

/// A glTF file with a change to its JSON.
fn edited(glb: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let (mut json, data) = parts(glb);
    change(&mut json);
    let mut text = serde_json::to_vec(&json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let word = |number: usize| (number as u32).to_le_bytes();
    [b"glTF", &word(2)[..], &word(28 + text.len() + data.len()), &word(text.len()), b"JSON", &text, &word(data.len()), b"BIN\0", data].concat()
}

fn all_near(a: &[f32], b: &[f32], by: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by)
}

#[test]
fn nothing_changed_gives_the_same_file() {
    let own = game_file();
    assert_eq!(apply(&own.0, own.1, &exported(&own, |_| {})).unwrap(), own.0);
    // neither does less than a step
    assert_eq!(apply(&own.0, own.1, &exported(&own, |drawables| drawables[0].geometries[0].positions[0][0] += 1e-5)).unwrap(), own.0);
}

/// What only other programs want to know, such as tangents, does not get in the way of putting the model back.
#[test]
fn an_export_with_everything_goes_back() {
    let own = game_file();
    let whole = |change: f32| {
        let mut drawables = model::drawables(&own.0, own.1).unwrap();
        drawables[0].geometries[0].positions[0][0] += change;
        let extras = model::Extras { all: true, ..Default::default() };
        model::glb_with("it", &drawables, &mut |_| None, &extras).unwrap()
    };
    let (plain, full) = (exported(&own, |_| {}), whole(0.0));
    assert!(full.len() > plain.len(), "there is more in it");
    assert_eq!(apply(&own.0, own.1, &full).unwrap(), own.0);
    let moved = apply(&own.0, own.1, &whole(0.25)).unwrap();
    assert_ne!(moved, own.0);
    assert_eq!(moved, apply(&own.0, own.1, &exported(&own, |drawables| drawables[0].geometries[0].positions[0][0] += 0.25)).unwrap());
}

#[test]
fn changes_are_in_the_file() {
    let own = game_file();
    let (contents, first) = &own;
    let old = model::drawables(contents, *first).unwrap().remove(0).geometries.remove(0);
    let glb = exported(&own, |drawables| {
        let shape = &mut drawables[0].geometries[0];
        // out of the box that the positions count in
        shape.positions.iter_mut().flatten().for_each(|number| *number *= 2.0);
        shape.normals[3] = [1.0, 0.0, 0.0];
        shape.uvs.as_mut().unwrap()[1] = [0.25, 0.75];
    });
    let out = apply(contents, *first, &glb).unwrap();
    let new = model::drawables(&out, *first).unwrap().remove(0).geometries.remove(0);
    let doubled: Vec<f32> = old.positions.iter().flatten().map(|number| 2.0 * number).collect();
    assert!(all_near(new.positions.as_flattened(), &doubled, 1e-4) && new.indices == old.indices);
    assert!(new.normals[3][0] > 0.99 && new.normals[..3] == old.normals[..3]);
    let uvs = [&old, &new].map(|shape| shape.uvs.clone().unwrap());
    assert_eq!((uvs[1][1], uvs[1][0], uvs[1][2]), ([0.25, 0.75], uvs[0][0], uvs[0][2]));

    // the boxes and the sphere are around it
    let file = Resource::new(&out, *first);
    let found = &search(&file)[0];
    let [low, high] = bounds(&new.positions);
    let model = file.near(found.models[0].at + 0x18).unwrap();
    let floats = |at: usize| file.list::<f32>(at, 4).unwrap();
    assert_eq!((floats(model), floats(model + 0x10)), (vec![low[0], low[1], low[2], low[0]], vec![high[0], high[1], high[2], high[0]]));
    assert_eq!((&floats(found.at + 0x30)[..3], &floats(found.at + 0x40)[..3]), (&low[..], &high[..]));
    let sphere = floats(found.at + 0x20);
    let radius = (0..3).map(|axis| (high[axis] - low[axis]).powi(2)).sum::<f32>().sqrt() / 2.0;
    assert!(all_near(&sphere, &[(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0, radius], 1e-5));
    // the first corner went the longest way: as far as it was from the middle
    let meshlet = file.far(found.models[0].geometries[0].1.meshlets + 0x18).unwrap() + 12;
    let grown = half(file.get(meshlet + 2).unwrap());
    let longest = 1.0 + 3f32.sqrt();
    assert!(grown >= longest - 1e-3 && grown < longest + 0.01, "{grown}");
    // everything else stays
    let others: Vec<usize> = (0..out.len()).filter(|at| out[*at] != contents[*at]).filter(|at| {
        !(found.at + 0x20..found.at + 0x50).contains(at) && !(model..model + 32).contains(at) && !(meshlet + 2..meshlet + 4).contains(at) && *at < *first
    }).collect();
    assert!(others.is_empty(), "{others:x?}");
}

/// Another program may have written the positions of the node and not those of the vertices, in another order, some of them
/// twice, and only the material tells which shape it is.
#[test]
fn files_of_other_programs() {
    let own = game_file();
    let old = model::drawables(&own.0, own.1).unwrap().remove(0).geometries.remove(0);
    let glb = edited(&exported(&own, |_| {}), |json| {
        json["nodes"][0]["scale"] = json!([2.0, 2.0, 2.0]);
        json["meshes"][0]["primitives"][0].as_object_mut().unwrap().remove("extras");
    });
    let out = apply(&own.0, own.1, &glb).unwrap();
    let new = model::drawables(&out, own.1).unwrap().remove(0).geometries.remove(0);
    let doubled: Vec<f32> = old.positions.iter().flatten().map(|number| 2.0 * number).collect();
    assert!(all_near(new.positions.as_flattened(), &doubled, 1e-4));

    let shape = |order: &[usize], indices: &[u32]| Shape { positions: order.iter().map(|vertex| old.positions[*vertex]).collect(), indices: indices.to_vec(), ..Default::default() };
    // old faces: 0 1 2, 0 2 3
    let mut other = shape(&[2, 0, 3, 1, 0], &[1, 3, 0, 4, 0, 2]);
    assert_eq!(same_faces(&other, &old).unwrap(), [Some(1), Some(3), Some(0), Some(2)]);
    // the two that stand for one vertex are apart
    other.positions[4][0] += 1.0;
    assert!(same_faces(&other, &old).is_err());
}

#[test]
fn what_cannot_be_done_is_refused() {
    let own = game_file();
    let refused = |glb: &[u8]| format!("{:#}", apply(&own.0, own.1, glb).expect_err("this was taken"));
    let says = |glb: &[u8], words: &[&str]| {
        let message = refused(glb);
        assert!(words.iter().all(|word| message.contains(word)), "{message}");
    };
    let plain = exported(&own, |_| {});
    let primitives = |change: fn(&mut Vec<Value>)| edited(&plain, |json| change(json["meshes"][0]["primitives"].as_array_mut().unwrap()));
    says(&exported(&own, |drawables| drawables[0].geometries[0].indices.extend([0, 1, 3])), &["3 triangles", "has 2", "no faces added or deleted"]);
    says(&exported(&own, |drawables| drawables[0].geometries[0].indices = vec![0, 1, 2, 0, 1, 3]), &["leave the faces"]);
    says(&edited(&plain, |json| json["materials"][0]["name"] = "paint".into()), &["Materials cannot be changed", "drawable0_shader0"]);
    says(&primitives(Vec::clear), &["shape 0 of drawable 0 is missing"]);
    says(&primitives(|all| all.push(all[0].clone())), &["both shape 0 of drawable 0"]);
    says(&primitives(|all| all[0]["extras"]["nyxara"]["geometry"] = 3.into()), &["Shapes cannot be added"]);
    says(&primitives(|all| all[0]["mode"] = 1.into()), &["not of triangles"]);
    says(&edited(&plain, |json| {
        json["materials"][0]["name"] = "wood".into();
        json["meshes"][0]["primitives"][0].as_object_mut().unwrap().remove("extras");
    }), &["the game has no material wood"]);
    says(b"this is no glTF file at all", &["glTF Binary"]);
    says(&plain[..plain.len() - 40], &["cut off"]);
}

/// A vehicle's wheels are of other files; they are in the glTF file but not looked at.
#[test]
fn shapes_of_other_files_are_left_out() {
    let own = game_file();
    let glb = exported(&own, |drawables| {
        let mut wheel = drawables[0].clone();
        wheel.geometries[0].positions[0] = [9.0; 3];
        drawables.push(wheel);
    });
    assert_eq!(apply(&own.0, own.1, &glb).unwrap(), own.0);
}

#[test]
fn only_the_boxes_of_what_moved_change() {
    let boxes = vec![[-1.0, -1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0]; 3];
    let model = Model { shapes: vec![square(), square()], boxes, holder: Some(0), ..Default::default() };
    let own = file(&[Making { models: vec![model], ..one(square()) }], &[]);
    let glb = exported(&own, |drawables| drawables[0].geometries[1].positions[2] = [1.0, 0.5, 0.0]);
    let out = apply(&own.0, own.1, &glb).unwrap();
    let file = Resource::new(&out, own.1);
    let at = file.near(search(&file)[0].models[0].at + 0x18).unwrap();
    let [whole, first, second] = file.get::<[[f32; 8]; 3]>(at).unwrap();
    assert_eq!(first, [-1.0, -1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(all_near(&second, &[-1.0, -1.0, -1.0, -1.0, 1.0, 0.5, 0.0, 1.0], 1e-3) && whole == second);
    // two shapes with one shader: the second is found by its number in the material's name
    let without = |glb: &[u8]| edited(glb, |json| {
        let primitives = json["meshes"][0]["primitives"].as_array_mut().unwrap();
        primitives.iter_mut().for_each(|primitive| drop(primitive.as_object_mut().unwrap().remove("extras")));
        primitives.reverse();
    });
    assert_eq!(apply(&own.0, own.1, &without(&glb)).unwrap(), out);
}

#[test]
fn skeletons_have_to_stay() {
    let mut making = one(MakingShape {
        columns: square().columns.into_iter().chain([(16, 4, 0x1C, [255, 0, 0, 0].repeat(4)), (20, 4, 0x1E, vec![0; 16])]).collect(),
        ..square()
    });
    let mut arm = nyxara_formats::model::Bone { name: "arm".into(), parent: Some(0), ..nyxara_formats::model::Bone::unknown(2) };
    arm.translation = [1.0, 2.0, 3.0];
    making.bones = vec![nyxara_formats::model::Bone::unknown(1), arm];
    let own = file(&[making], &[]);
    let plain = exported(&own, |_| {});
    assert_eq!(apply(&own.0, own.1, &plain).unwrap(), own.0);
    // it stays where its bones are, whatever its node says
    assert_eq!(apply(&own.0, own.1, &edited(&plain, |json| json["nodes"][3]["translation"] = json!([5.0, 0.0, 0.0]))).unwrap(), own.0);
    let refused = |change: fn(&mut Value)| format!("{:#}", apply(&own.0, own.1, &edited(&plain, change)).unwrap_err());
    assert!(refused(|json| json["nodes"][1]["name"] = "leg".into()).contains("the bone arm is missing"));
    assert!(refused(|json| json["nodes"][1]["translation"] = json!([1.0, 3.0, 0.0])).contains("the bone arm was moved"));
    assert!(refused(|json| json["skins"] = json!([])).contains("skeletons"));
    assert!(refused(|json| json["skins"][0]["joints"] = json!([0])).contains("1 bones"));
}

/// Nyxara 1.0.2 left bones of clothes out: what was saved with it still goes back.
#[test]
fn bones_of_clothes_may_be_missing() {
    let bone = |hash, name: &str, under| nyxara_formats::model::Bone { name: name.into(), under, ..nyxara_formats::model::Bone::unknown(hash) };
    let mut making = one(MakingShape {
        columns: square().columns.into_iter().chain([(16, 4, 0x1C, [255, 0, 0, 0].repeat(4)), (20, 4, 0x1E, vec![0; 16])]).collect(),
        ..square()
    });
    making.bones = vec![bone(1, "arm", 0)];
    making.others = vec![vec![bone(2, "sleeve", 1)]];
    let own = file(&[making], &[]);
    let with = |bones: Vec<nyxara_formats::model::Bone>| apply(&own.0, own.1, &exported(&own, |drawables| drawables[0].bones = bones)).map_err(|error| format!("{error:#}"));
    assert_eq!(apply(&own.0, own.1, &exported(&own, |drawables| assert_eq!(drawables[0].bones.len(), 2))).unwrap(), own.0);
    assert_eq!(with(vec![bone(1, "arm", 0)]).unwrap(), own.0);
    assert!(with(vec![bone(2, "sleeve", 1)]).unwrap_err().contains("the bone arm is missing"));
    let three = vec![bone(1, "arm", 0), bone(2, "sleeve", 1), bone(3, "cuff", 1)];
    assert!(with(three).unwrap_err().contains("3 bones, and the game's has 2"));
}

/// Exports a model and puts it back: once as it is, once with the first shape of each drawable doubled and one vertex
/// pulled out. Returns how many meshlets it has.
fn there_and_back(contents: &[u8], first: usize) -> Result<usize> {
    let mut drawables = model::drawables(contents, first)?;
    let glb = |drawables: &[Drawable]| model::glb("it", drawables, &mut |_| None);
    ensure!(apply(contents, first, &glb(&drawables)?)? == contents, "unchanged, it comes back with another content");
    for drawable in &mut drawables {
        if let Some(shape) = drawable.geometries.iter_mut().find(|shape| shape.positions.len() > 2) {
            let middle = shape.positions[0];
            shape.positions.iter_mut().for_each(|position| *position = std::array::from_fn(|axis| 2.0 * position[axis] - middle[axis]));
            shape.positions[1][0] += 0.5;
        }
    }
    let out = apply(contents, first, &glb(&drawables)?)?;
    let again = model::drawables(&out, first)?;
    let file = Resource::new(&out, first);
    let places: Vec<_> = search(&file).into_iter().flat_map(|found| found.models).flat_map(|model| model.geometries).collect();
    let pairs = again.iter().zip(&drawables).flat_map(|(new, old)| new.geometries.iter().zip(&old.geometries));
    let mut count = 0;
    for ((new, wanted), (_, buffers)) in pairs.zip(&places) {
        ensure!(new.normals == wanted.normals, "a normal was changed");
        ensure!(new.positions.len() == wanted.positions.len(), "{} vertices instead of {}", new.positions.len(), wanted.positions.len());
        let [low, high] = bounds(&wanted.positions);
        // the coarsest step that there can be, and what the floats of a large model leave out
        let size = (0..3).map(|axis| high[axis] - low[axis]).fold(0.0, f32::max);
        let far = low.iter().chain(&high).fold(0f32, |far, number| far.max(number.abs()));
        let step = Vertices::read(&file, buffers.vertices)?.grid().map_or(0.0, |grid| grid.step.iter().fold(0f32, |most, step| most.max(step.abs())));
        let most = step + 1e-5 * size + 1e-6 * far;
        if let Some(vertex) = (0..new.positions.len()).find(|vertex| !all_near(&new.positions[*vertex], &wanted.positions[*vertex], most)) {
            bail!("vertex {vertex} of {} is at {:?} and not at {:?}, by more than {most}: buffer 0x{:X}", new.positions.len(), new.positions[vertex], wanted.positions[vertex], buffers.vertices);
        }
        // a record starts with the number of triangles less 1 and that of vertices less 1
        let meshlets = model::meshlets::Meshlets::read(&file, buffers.meshlets)?;
        for meshlet in &meshlets.all {
            let word = value::<u16>(&out, meshlet.at).unwrap() as usize;
            ensure!(word & 0x7F == meshlets.vertices(meshlet).len() - 1, "a meshlet has another number of vertices than it says");
        }
        count += meshlets.all.len();
    }
    Ok(count)
}

/// Every 40th model of the game, or as many as NYXARA_STEP says.
#[test]
#[ignore = "needs NYXARA_GAME_DIR"]
fn models_of_the_game_come_back() {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
    let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(40);
    let (good, meshlets) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let failed = std::sync::Mutex::new(Vec::new());
    for archive in ctx.archives(&folder).unwrap() {
        let models = archive.entries.iter().filter(|entry| entry.kind.is_some_and(|kind| [2, 3, 4].contains(&kind)) && entry.first > 0 && entry.size < 16 << 20);
        models.step_by(step).collect::<Vec<_>>().par_iter().for_each(|entry| {
            let contents = archive.read(&ctx.exe, entry).unwrap();
            // some files have no shape at all
            if model::drawables(&contents, entry.first as usize).is_ok_and(|all| all.iter().all(|one| one.geometries.is_empty())) {
                return;
            }
            match there_and_back(&contents, entry.first as usize) {
                Ok(count) => {
                    good.fetch_add(1, Ordering::Relaxed);
                    meshlets.fetch_add(count, Ordering::Relaxed);
                }
                Err(error) => failed.lock().unwrap().push(format!("{}/{}: {error:#}", archive.label, ctx.name(entry))),
            }
        });
    }
    let failed = failed.into_inner().unwrap();
    println!("{good:?} models came back, with {meshlets:?} meshlets; {} failed", failed.len());
    assert!(failed.is_empty(), "{:#?}", &failed[..failed.len().min(30)]);
    assert!(good.into_inner() > 0);
}
