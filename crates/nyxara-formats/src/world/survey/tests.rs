use nyxara_formats::pso::making::{item, Making, Member, Put, Put::*};
use nyxara_formats::world::survey::*;

const RECORD: u8 = 5;
const LINK: u8 = 7;
const FLOAT: u8 = 33;
const POINT: u8 = 49;
const WORD: u8 = 21;
const LIST: u8 = 82;
const MAP: u8 = 113;

fn spot(x: f32, y: f32, z: f32) -> [Put; 4] {
    [Float(x), Float(y), Float(z), Word(0)]
}

fn many(block: u32, count: u16) -> [Put; 4] {
    [Link(block, 0), Short(count), Short(count), Word(0)]
}

fn member(name: &str, at: u32, kind: u8, item: u16, detail: u32) -> Member {
    (id(name), at, kind, item, detail)
}

fn found(data: &Making, sorts: &'static [Sort]) -> Survey {
    let (file, first) = data.resource(1);
    let long = |hash: u64| (hash == 0x1122_3344_5566_7788).then(|| "a_picture".to_string());
    let of = |file: &[u8], first: u64| Survey::of(sorts, file, first as usize, "x.rpf/file", &|_| None, &long).unwrap();
    // both forms say the same
    let (one, other) = (of(&file, first), of(&data.file(1), 0));
    assert_eq!(one.lines, other.lines);
    one
}

fn topic(survey: Survey, name: &str) -> (Vec<Value>, Vec<String>) {
    let topic = survey.topics().unwrap().into_iter().find(|topic| topic.name == name).unwrap_or_else(|| panic!("no {name}"));
    let parts = topic.model.map_or(Vec::new(), |model| {
        let json = nyxara_formats::model::gltf::parts(&model).0;
        json["nodes"].as_array().unwrap().iter().filter_map(|node| node["name"].as_str().filter(|_| node["mesh"].is_u64()).map(str::to_string)).collect()
    });
    (topic.lines.iter().map(|line| serde_json::from_str(line).unwrap()).collect(), parts)
}

#[test]
fn a_car_park() {
    let case = |first: u32| [member("vPosition", first, POINT, 0, 0), member("vOrientation", first + 16, POINT, 0, 0), member("vScale", first + 32, POINT, 0, 0)];
    let mut members = case(0x20).to_vec();
    members.extend([member("ParkingZones", 0, LIST, 5, 0), member("Entrances", 0x10, LIST, 6, 0), item(LINK, 0), item(RECORD, 0xFBD8_F84E)]);
    let bend = [member("vCenter", 0, POINT, 0, 0), member("fRadius", 16, FLOAT, 0, 0), member("fArcLength", 20, FLOAT, 0, 0)];
    let data = Making::default().class(0x8FEC_9510, 0x50, &members).class(0xC1E8_2AF8, 0x30, &case(0)).class(0x627A_945E, 0x20, &bend).class(0xFBD8_F84E, 0x10, &[member("vPosition", 0, POINT, 0, 0)])
        .block(0x8FEC_9510, &[many(2, 2).to_vec(), many(5, 1).to_vec(), spot(10.0, 20.0, 5.0).to_vec(), spot(0.0, 0.0, 1.0).to_vec(), spot(40.0, 30.0, 6.0).to_vec()].concat())
        .block(7, &[Link(3, 0), Link(4, 0)])
        .block(0xC1E8_2AF8, &[spot(1.0, 2.0, 3.0), spot(0.0, 0.0, 0.0), spot(9.0, 5.0, 2.0)].concat())
        .block(0x627A_945E, &[spot(0.0, 0.0, 0.0).to_vec(), vec![Float(12.0), Float(20.0), Word(0), Word(0)]].concat())
        .block(0xFBD8_F84E, &spot(5.0, 5.0, 5.0));
    let (lines, parts) = topic(found(&data, WORLD), "car_parks");
    assert_eq!((lines.len(), &lines[0]["vScale"], &lines[0]["file"], lines[0]["ParkingZones"][1]["fRadius"].as_f64()), (1, &json!([40.0, 30.0, 6.0]), &json!("x.rpf/file"), Some(12.0)));
    assert_eq!(parts, ["bend", "car park", "row", "way in"]);
}

/// A square of the map with one point and one link to the next square.
fn square(number: u16, x: f32) -> Making {
    let address = |square: u16| Word(square as u32);
    let mut point = vec![Float(x), Float(0.0), Float(1.0), Raw(vec![0; 8]), address(number), Word(0), Word(0), Word(0), Raw(vec![0; 4])];
    point.extend([Raw(vec![0, 0, 0, 3]), Raw(vec![0; 8])]);
    let link = [address(number), address(number + 1), Float(4.0), Float(2.0), Raw(vec![0; 10]), Byte(2), Byte(1), Raw(vec![0; 4])];
    Making::default().class(ROAD_NODE, 52, &[(1, 0, POINT, 0, 0)]).class(ROAD_LINK, 32, &[member("LaneWidth", 8, FLOAT, 0, 0), member("CentralReservationWidth", 12, FLOAT, 0, 0)])
        .block(ROAD_NODE, &point).block(ROAD_LINK, &link)
}

#[test]
fn roads_go_from_square_to_square() {
    let mut all = found(&square(1, 0.0), WORLD);
    all.join(found(&square(2, 50.0), WORLD));
    let mut sketch = Sketch::default();
    all.roads.draw(&mut sketch);
    let parts = sketch.parts();
    // from west to east: the way back is on the north side, and there are 2 m between
    assert_eq!((parts.len(), &parts[0].name[..], &parts[0].positions[..2]), (1, "B", &[[0.0, 5.0, 1.0], [0.0, -9.0, 1.0]][..]));
    let (lines, parts) = topic(all, "road_links");
    assert_eq!((lines.len(), &lines[0]["LaneWidth"], &parts[..]), (2, &json!(4.0), &["B".to_string()][..]));
}

#[test]
fn zones_by_what_they_are_for() {
    let node = [member("Name", 0, 74, 0, 0), member("Shape", 8, LINK, 0, 0), member("Components", 16, LIST, 3, 0), item(LINK, 0)];
    let data = Making::default().class(0xB555_01C9, 0x20, &node).class(0xFC24_FA58, 0x18, &[member("Verts", 0, LIST, 3, 0), (0x01B4_3D17, 16, FLOAT, 0, 0), member("Height", 20, FLOAT, 0, 0), item(48, 0)])
        .class(0x9AF9_C1EC, 0x10, &[member("Density", 0, FLOAT, 0, 0)])
        .block(0xB555_01C9, &[vec![Word(5), Word(0), Link(2, 0)], many(4, 1).to_vec()].concat())
        .block(0xFC24_FA58, &[many(3, 3).to_vec(), vec![Float(1.0), Float(8.0)]].concat())
        .block(48, &[0.0, 0.0, 10.0, 0.0, 0.0, 10.0].map(Float)).block(7, &[Link(5, 0)]).block(0x9AF9_C1EC, &[Float(0.5), Word(0), Word(0), Word(0)]);
    let (lines, parts) = topic(found(&data, WORLD), "zones");
    assert_eq!((&lines[0]["Components"][0]["Density"], &lines[0]["Shape"]["Height"], &parts[..]), (&json!(0.5), &json!(8.0), &["fog".to_string()][..]));
}

#[test]
fn a_mission_has_its_stages() {
    let person = [member("Position", 0, POINT, 0, 0), member("Rotation", 16, POINT, 0, 0), member("Model", 32, 74, 0, 0), (0x15B4_F860, 40, 8, 0, 0)];
    let pair = |kind: u8, detail: u32| [member("Key", 0, 74, 0, 0), member("Item", 16, kind, 0, detail)];
    let data = Making::default().class(0xF4FC_446B, 0x20, &[(0x6FA9_4088, 0, MAP, 0, 0)]).class(0x201, 0x30, &pair(MAP, 0)).class(0x202, 0x40, &pair(RECORD, 0x203)).class(0x203, 0x30, &person)
        .block(0xF4FC_446B, &[Raw(vec![0; 8]), Link(2, 0), Short(1), Short(1), Raw(vec![0; 12])])
        .block(0x201, &[Word(7), Word(0), Word(0), Word(0), Raw(vec![0; 8]), Link(3, 0), Short(1), Short(1), Raw(vec![0; 12])])
        .block(0x202, &[vec![Word(8), Word(0), Word(0), Word(0)], spot(1.0, 2.0, 3.0).to_vec(), spot(0.0, 0.0, 90.0).to_vec(), vec![Word(0x99), Word(0), Raw(0x1122_3344_5566_7788u64.to_le_bytes().to_vec())]].concat());
    let (lines, parts) = topic(found(&data, WORLD), "missions");
    let person = &lines[0]["0x6FA94088"][0]["Item"][0]["Item"];
    assert_eq!((&person["Position"], &person["0x15B4F860"], &parts[..]), (&json!([1.0, 2.0, 3.0]), &json!("a_picture"), &["people".to_string()][..]));
}

#[test]
fn water_cover_and_lists() {
    let sides = ["minX", "minY", "maxX", "maxY"].into_iter().enumerate().map(|(n, side)| member(side, 2 * n as u32, 18, 0, 0));
    let water: Vec<Member> = sides.chain([member("z", 8, FLOAT, 0, 0), member("Type", 12, 17, 0, 0)]).collect();
    let cover = [member("vPos", 0, POINT, 0, 0), member("Direction", 16, FLOAT, 0, 0), member("fCoverHeight", 20, FLOAT, 0, 0), member("secret", 24, FLOAT, 0, 0)];
    let data = Making::default().class(0x73C7_00A6, 16, &water).class(0x0BCB_00E4, 32, &cover).class(0x40E7_9F52, 16, &[member("Name", 0, WORD, 0, 0)])
        .block(0x73C7_00A6, &[Short(-10i16 as u16), Short(0), Short(10), Short(20), Float(-1.5), Byte(3), Raw(vec![0; 3])])
        .block(0x0BCB_00E4, &[spot(1.0, 1.0, 1.0).to_vec(), vec![Float(90.0), Float(1.0), Float(5.0), Word(0)]].concat())
        .block(0x40E7_9F52, &[Word(12), Word(0), Word(0), Word(0)]);
    let all = found(&data, WORLD);
    assert_eq!(all.sketches["water"].is_empty() || all.sketches["cover"].is_empty(), false);
    let topics = all.topics().unwrap();
    assert_eq!(topics.iter().map(|topic| (topic.name, topic.lines.len(), topic.model.is_some())).collect::<Vec<_>>(), [("cover", 1, true), ("water", 1, true)]);
    assert!(topics[0].lines[0].contains("\"fCoverHeight\":1.0") && !topics[0].lines[0].contains("5.0"), "{}", topics[0].lines[0]);
    let lists = found(&data, LISTS).topics().unwrap();
    assert_eq!((lists.len(), lists[0].name, lists[0].model.is_none()), (1, "tattoos", true));
    // no game data at all
    assert!(Survey::of(WORLD, b"RSC7", 0, "x", &|_| None, &|_| None).unwrap().is_empty());
}

#[test]
fn many_of_the_same_and_what_hides_others() {
    let mut batch = vec![0u8; 368];
    batch[0x44..0x48].copy_from_slice(&7u32.to_le_bytes());
    batch[0x60..0x64].copy_from_slice(&80f32.to_le_bytes());
    let mut values = vec![Raw(batch[..0x90].to_vec()), Link(2, 0), Short(1), Short(1)];
    values.push(Raw(batch[0x9C..].to_vec()));
    let matrix = [1.0, 0.0, 0.0, 100.5, 0.0, 1.0, 0.0, 200.25, 0.0, 0.0, 1.0, 30.0f32];
    let model = [vec![Raw(vec![0; 0x28]), Link(4, 0)], vec![Short(36), Short(1), Word(0), Raw(vec![0; 8])]].concat();
    let data = Making::default().class(THINGS, 368, &[]).class(0xA36C_4EAD, 64, &[])
        .block(THINGS, &values).block(0xEA6B_3A96, &[matrix.map(Float).to_vec(), vec![Raw(vec![0; 16])]].concat())
        .block(0xA36C_4EAD, &model).block(17, &[[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0f32].map(Float).to_vec(), vec![Raw(vec![0, 1, 2])]].concat());
    let (lines, parts) = topic(found(&data, WORLD), "many_things");
    assert_eq!((&lines[0]["places"][0][0], &lines[0]["places"][0][1], &lines[0]["seen_from"], &parts[..]), (&json!(100.5), &json!(200.25), &json!(80.0), &["things".to_string()][..]));
    assert_eq!(topic(found(&data, WORLD), "occluders").1, ["mesh"]);
}
