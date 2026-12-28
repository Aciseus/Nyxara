use nyxara_core::resource::making::{floats, Put};
use nyxara_formats::models::vehicle::recipe::Attachment;
use nyxara_formats::models::vehicle::wheels::*;
use std::f32::consts::PI;

const LEFT: &str = "wheel_lf";
const RIGHT: &str = "wheel_rf";

fn near(a: &[f32], b: &[f32]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} is not {b:?}");
}

#[test]
fn bones_of_wheels() {
    let axles = [LEFT, "wheel_rm2", "wheel_rr", "chassis"].map(|name| Axle::of(joaat(name)));
    assert_eq!(axles, [Some(Axle::Front), Some(Axle::Middle), Some(Axle::Back), None]);
    // the lists above have what the game's list has: 4 in front, 12 in the middle, 6 at the back
    assert_eq!((FRONT.len() + MORE_FRONT.len(), MIDDLE.len() + MORE_MIDDLE.len(), BACK.len() + MORE_BACK.len()), (4, 12, 6));
}

#[test]
fn sizes_and_their_changes() {
    let all = Change { axle: 3, ..Default::default() };
    let size = |rim: f32, changes: &[Change], axle: Axle| Wheel::new(rim, 0.3, 0.1, changes, axle).map(|wheel| [wheel.rim, wheel.tyre, wheel.width, wheel.rim_width]);
    let is = |got: Option<[f32; 4]>, wanted: [f32; 4]| near(&got.unwrap(), &wanted);
    // the rim's share counts for the tyre as it is in the end
    let changes = [Change { share: 0.7, ..all }, Change { tyre: 0.0125, adds: true, ..all }, Change { width: 0.03, adds: true, ..all }];
    is(size(0.261, &changes, Axle::Front), [0.21875, 0.3125, 0.23, 0.23]);
    is(size(0.2, &[Change { share: 0.76, ..all }, Change { share: -0.1, adds: true, ..all }], Axle::Back), [0.66 * 0.3, 0.3, 0.2, 0.2]);
    // the vehicle's own rim, which has to fit into the tyre
    is(size(0.261, &[], Axle::Front), [0.261, 0.3, 0.2, 0.2]);
    is(size(0.4, &[], Axle::Front), [0.297, 0.3, 0.2, 0.2]);
    let large = Wheel::new(5.5, 6.0, 0.1, &[], Axle::Front).unwrap();
    assert_eq!((large.rim, large.tyre), (4.99, 5.0));
    // each axle for itself
    let changes = [Change { axle: 2, width: 0.06, adds: true, ..all }, Change { axle: 1, tyre: 0.4, ..all }, Change { axle: 0, rim: 0.15, tyre: 0.5, width: 0.4, ..all }];
    is(size(0.2, &changes, Axle::Front), [0.15, 0.5, 0.4, 0.4]);
    is(size(0.2, &changes, Axle::Middle), [0.2, 0.4, 0.2, 0.2]);
    is(size(0.2, &changes, Axle::Back), [0.2, 0.3, 0.26, 0.26]);
    // one for a single wheel, and no rim at all
    assert_eq!((size(0.2, &[Change { wheel: 9, ..all }], Axle::Front), size(0.0, &[], Axle::Front)), (None, None));
}

/// The part of a `.zft` file that leads to its collision shapes: a wheel on the left and one on the right.
fn breakable() -> Vec<u8> {
    let mut file = vec![0; 0x500];
    for (at, to) in [(0x10, 0x100), (0x120, 0x140), (0x1B0, 0x1C0), (0x1C0, 0x1E0), (0x1C8, 0x210), (0x20, 0x240), (0x28, 0x3A0)] {
        file.put_address(at, to);
    }
    // half the width and the radius of two shapes
    for (shape, sizes) in [(0x1E0, [0.1, 0.0, 0.3]), (0x210, [0.15, 0.0, 0.4])] {
        file.put(shape + 0x20, floats(&sizes));
    }
    // of three groups, the last two are wheels; they have pieces 2 and 1, and these shapes 0 and 1
    file.put(0x34, 3u16.to_le_bytes());
    for (group, bone, piece) in [(1, LEFT, 2u16), (2, RIGHT, 1)] {
        file.put(0x240 + 0x70 * group + 8, joaat(bone).to_le_bytes());
        file.put(0x240 + 0x70 * group + 0x1A, piece.to_le_bytes());
    }
    file.put(0x3A0 + 0x50 + 0x4A, 1u16.to_le_bytes());
    file
}

#[test]
fn collision_shapes_of_wheels() {
    let file = breakable();
    let of = |bytes: &[u8], first: usize, bone: &str| collision(&Resource::new(bytes, first), joaat(bone));
    assert_eq!([LEFT, RIGHT, "wheel_lr"].map(|bone| of(&file, file.len(), bone)), [Some((0.3, 0.1)), Some((0.4, 0.15)), None]);
    assert_eq!((of(&file[..0x200], 0x200, LEFT), of(&file, 0x100, LEFT)), (None, None));
}

#[test]
fn wheels_go_to_their_places() {
    let shape = |positions: Vec<[f32; 3]>| Geometry { positions, indices: vec![0, 1, 2], ..Default::default() };
    let bone = |name: &str, at: [f32; 3]| {
        let mut bone = Bone::unknown(joaat(name));
        bone.inverse_bind[12..15].copy_from_slice(&at.map(|number| -number));
        bone
    };
    let rim = Geometry { normals: vec![[1.0, 0.0, 0.0], [0.6, 0.8, 0.0], [0.0, 0.0, 1.0]], ..shape(vec![[-0.25, 0.0, 0.5], [0.25, 0.5, 0.0], [0.0, 0.0, -0.5]]) };
    let rim = vec![Drawable { geometries: vec![rim], diffuse: vec![Some(7)], ..Default::default() }];
    // the first vertex is on the inner edge, the third half on it
    let mut tyre = shape(vec![[0.25, 0.0, 0.5], [0.0, 0.0, 0.75], [0.0, 0.0, -0.75]]);
    tyre.joints = vec![[0; 8], [1, 0, 0, 0, 0, 0, 0, 0], [0, 1, 0, 0, 0, 0, 0, 0]];
    tyre.weights = vec![[255, 0, 0, 0, 0, 0, 0, 0], [255, 0, 0, 0, 0, 0, 0, 0], [128, 128, 0, 0, 0, 0, 0, 0]];
    let tyre = vec![Drawable { geometries: vec![tyre], bones: vec![Bone::unknown(EDGE[0]), Bone::unknown(5)], ..Default::default() }];

    let on = |name: &str, turn: [f32; 4], left: bool| Attachment { bone: joaat(name), turn, left, mirror: false };
    let (straight, around_axle, around_up) = ([0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 0.0, PI], [0.0, 0.0, 1.0, PI]);
    // the third is at a bone that the vehicle does not have
    let on_rim = Part { model: 1, attachments: vec![on(LEFT, straight, true), on(RIGHT, around_axle, false), on("wheel_lr", straight, true)] };
    let on_tyre = Part { model: 2, attachments: vec![on(LEFT, straight, true), on(RIGHT, around_up, false)] };
    let recipe = Recipe { changes: vec![Change { axle: 3, share: 0.5, ..Default::default() }], rims: [0.2, 0.2, -1.0], ..Default::default() };
    let bones = [bone("chassis", [0.0; 3]), bone(LEFT, [-1.0, 2.0, 0.5]), bone(RIGHT, [1.0, 2.0, 0.5])];
    let file = breakable();
    let wheels = all(&Resource::new(&file, file.len()), &bones, &recipe, [(&on_rim, &rim), (&on_tyre, &tyre)]);
    let shapes: Vec<&Geometry> = wheels.iter().map(|wheel| &wheel.geometries[0]).collect();
    // a rim and a tyre each; only the right rim is mirrored, so its faces are turned over
    assert_eq!(shapes.iter().map(|shape| shape.indices[1]).collect::<Vec<_>>(), [1, 1, 2, 1]);
    assert!(wheels.iter().all(|wheel| wheel.bones.is_empty()) && shapes.iter().all(|shape| shape.joints.is_empty()));
    assert_eq!((&wheels[0].diffuse, wheels[1].diffuse.len()), (&vec![Some(7)], 0));

    // left: the tyre is 0.3 high and 0.2 wide, the rim half as high
    near(shapes[0].positions.as_flattened(), &[-1.1, 2.0, 0.65, -0.9, 2.15, 0.5, -1.0, 2.0, 0.35]);
    near(shapes[1].positions.as_flattened(), &[-0.9, 2.0, 0.65, -1.0, 2.0, 0.8, -1.0, 2.0, 0.5 - 0.2625]);
    // right: 0.4 high and 0.3 wide
    near(&shapes[2].positions[0], &[1.15, 2.0, 0.3]);
    near(&shapes[3].positions[0], &[0.85, 2.0, 0.7]);
    // the rim got wider by 0.4 and higher by 0.3
    let length = (1.5f32.powi(2) + (0.8f32 / 0.3).powi(2)).sqrt();
    near(shapes[0].normals.as_flattened(), &[1.0, 0.0, 0.0, 1.5 / length, 0.8 / 0.3 / length, 0.0, 0.0, 0.0, 1.0]);
    near(&shapes[2].normals[0], &[-1.0, 0.0, 0.0]);
    assert!(shapes[1].normals.is_empty());
}
