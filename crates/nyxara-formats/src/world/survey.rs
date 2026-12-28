//! What the game knows about its world besides the models that stand in it: roads, car parks, lifts, places where people do
//! something, cover, water, zones, missions. Also lists that are kept in the same way: tattoos, shops, number plates, the story.
//!
//! All of it is game data that carries its own schema, so one table is enough to read it (`WORLD`, `LISTS`): which class of record is
//! which sort of thing, and what of it can be drawn. A thing becomes a line of JSON with the names of its fields, and what has a
//! place also a simple solid in a model of the whole map (`sketch.rs`).
//!
//! Roads and pavements are nets: a file has the points of one square of the map, and links lead to points of others. They are
//! drawn when all files are read.

mod net;
mod sketch;

use net::Net;
use nyxara_core::error::Result;
use nyxara_core::hash::joaat_exact;
use nyxara_formats::pso::{is_resource, Layout, Record, Words};
use nyxara_formats::shapes;
use serde_json::{json, Value};
use sketch::{spun, turned, Sketch};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// One sort of thing.
pub struct Sort {
    /// What the files with it are called.
    pub name: &'static str,
    /// The classes of its records.
    classes: &'static [u32],
    /// How it looks.
    draw: Option<fn(&Record, &mut Sketch)>,
    /// What is told of it: everything if there is nothing here.
    tell: Option<fn(&Record, Words) -> Value>,
}

const fn list(name: &'static str, classes: &'static [u32]) -> Sort {
    Sort { name, classes, draw: None, tell: None }
}

const fn drawn(name: &'static str, class: &'static [u32], draw: fn(&Record, &mut Sketch)) -> Sort {
    Sort { name, classes: class, draw: Some(draw), tell: None }
}

const ROAD_NODE: u32 = 0xA2A1_07F9;
const ROAD_LINK: u32 = 0x7177_E247;
const PAVEMENT_NODE: u32 = 0x4521_0129;
const PAVEMENT_LINK: u32 = 0x0619_1E31;

/// What has a place in the world.
pub const WORLD: &[Sort] = &[
    list("road_points", &[ROAD_NODE]),
    list("road_links", &[ROAD_LINK]),
    drawn("road_edges", &[0x36F1_DA61], road_edge),
    Sort { draw: Some(junction), ..list("junction_heights", &[0x9799_6DFF]) },
    list("traffic_lights", &[0xEBA8_AEBB]),
    list("traffic_starts", &[0xBA3E_78E9]),
    list("railways", &[0x79C4_2C7C]),
    drawn("stations", &[0x27BE_6FDC], station),
    list("pavement_points", &[PAVEMENT_NODE]),
    list("pavement_links", &[PAVEMENT_LINK]),
    drawn("car_parks", &[0x8FEC_9510], car_park),
    list("car_park_times", &[0x5518_2E04]),
    drawn("lifts", &[0xD0AB_E96F], lift),
    list("lift_cars", &[0x852D_7582]),
    drawn("scenarios", &[0x12B5_3255], scenario),
    list("scenario_chains", &[0x1FCE_D0E2]),
    drawn("scenario_groups", &[0xCDDA_BA88], cluster),
    Sort { tell: Some(cover_about), ..drawn("cover", &[0x0BCB_00E4], cover) },
    list("cover_changes", &[0x0904_902E]),
    drawn("water", &[0x73C7_00A6], water),
    list("water_settings", &[0xED16_2196]),
    drawn("occluders", &[0x3A28_2E1D, 0xA36C_4EAD], occluder),
    drawn("reflections", &[0x7BEF_699E], reflection),
    drawn("zones", &[0xB555_01C9], zone),
    list("zone_layers", &[0x78BA_5FA7, 0xEC61_0DF1]),
    Sort { draw: Some(placed), tell: Some(placed_about), ..list("many_things", &[THINGS, PLANTS]) },
    Sort { tell: Some(lamps), ..list("lamps", &[WITH_LAMPS]) },
    drawn("recordings", &[0xC90D_1C34], recording),
    drawn("chases", &[0x25A6_2B77], chase),
    drawn("missions", &[0xF4FC_446B], mission),
    drawn("schedules", &[0x8CEE_47F4], schedule),
    list("people_by_time", &[0xC46F_7DD8]),
    list("people_by_zone", &[0xB0E8_C51C]),
    list("people_limits", &[0x436D_7D1C]),
    list("scenario_switches", &[0xC9AE_DC3F]),
    list("map_cells", &[0x9C83_4886]),
];

/// What has none.
pub const LISTS: &[Sort] = &[
    list("tattoos", &[0x40E7_9F52]),
    list("skin_marks", &[0x8A64_1355]),
    list("skin_mark_pictures", &[0xAA69_0696]),
    list("skin_mark_materials", &[0x18A7_4DD2]),
    list("skin_tones", &[0x27A7_A4EF]),
    list("skin_materials", &[0x2868_9F25]),
    list("face_networks", &[0x051C_6B17, 0xD96E_7B60]),
    list("shop_menus", &[0xA0FD_CBA2]),
    list("shop_stock", &[0xBE8E_EB8D, 0x7922_35FD]),
    list("prices", &[0x1E28_ED16]),
    list("number_plates", &[0xAF8B_78F0]),
    list("number_plate_presets", &[0x2711_8382]),
    list("number_plate_layouts", &[0x47CB_0E95]),
    list("number_plate_letters", &[0x085E_175B]),
    list("window_tints", &[0xEF71_C095]),
    list("livery_stickers", &[0xED9C_F5DF]),
    list("livery_sticker_packs", &[0x4AC0_906E]),
    list("livery_layouts", &[0xB0DD_20CB]),
    list("livery_wraps", &[0x5EB5_E655]),
    list("story_nodes", &[0x199C_43CD]),
    list("story_order", &[0xBDDC_5950]),
    list("cutscene_events", &[0x64E8_AC67]),
    list("police_radio", &[0x32FE_61ED]),
    list("font_sizes", &[0x8731_EC16]),
];

/// The names of members that are needed here or that a list of names may not have. Their hashes tell large letters from small ones.
const NAMES: &[&str] = &[
    "Name", "Version", "Flags", "Position", "Rotation", "Scale", "Model", "Outfit", "Radius", "Heading", "Height", "Key", "Item", "Type", "Index", "Region", "Address", "Links", "Nodes", "Shape", "Components", "LayerName",
    "Verts", "Radii", "Center", "Extents", "Start", "End", "Filename", "vPosition", "vOrientation", "vScale", "vCenter", "fArcLength", "fRadius", "fHeading", "fYaw", "ParkingZones", "Entrances", "EntranceType", "DensityName",
    "Densities", "CarParks", "Cars", "Shafts", "Speed", "Acceleration", "PavementNodes", "PavementLinks", "HeadingLength", "SourceNode", "TargetNode", "OtherNode", "WidthLeft", "WidthRight", "DirectionFlags", "PedDensity",
    "LaneWidth", "CentralReservationWidth", "Tilt", "Distance", "StreetName", "SpeedLimit", "NumLinks", "Density", "HeightSamples", "MinX", "MinY", "MaxZ", "LinkHeading", "LinkLength", "vPos", "Direction", "fCoverHeight", "Usage",
    "WaterQuads", "minX", "minY", "maxX", "maxY", "z", "offset", "IsInvisible", "HasLimitedDepth", "NoStencil", "Flag", "Orientation", "Volumes", "Tasks", "Priority", "PedRole", "StartTime", "EndTime", "TasksName", "SpawnDistance",
    "ModelSets",
];

fn id(name: &str) -> u32 {
    joaat_exact(name)
}

/// The names above by their hashes.
fn own_names() -> &'static HashMap<u32, &'static str> {
    static KNOWN: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    KNOWN.get_or_init(|| NAMES.iter().chain(net::ROADS.iter()).map(|name| (id(name), *name)).collect())
}

/// Everything of these sorts that was found.
#[derive(Default)]
pub struct Survey {
    lines: BTreeMap<&'static str, Vec<String>>,
    sketches: BTreeMap<&'static str, Sketch>,
    roads: Net,
    pavements: Net,
}

/// What there is of one sort.
pub struct Topic {
    pub name: &'static str,
    /// The things, each as JSON.
    pub lines: Vec<String>,
    /// Where they are, as glTF.
    pub model: Option<Vec<u8>>,
}

impl Survey {
    /// Looks for things of `sorts` in a file. `path` is where it is, `words` knows names; `long` knows those of models and pictures.
    pub fn of(sorts: &'static [Sort], contents: &[u8], first: usize, path: &str, words: Words, long: &dyn Fn(u64) -> Option<String>) -> Result<Survey> {
        let mut found = Survey::default();
        if !contents.starts_with(b"PSIN") && !is_resource(contents) { return Ok(found); }
        let Ok(layout) = Layout::any(contents, first) else { return Ok(found) };
        let words = |hash: u32| words(hash).or_else(|| own_names().get(&hash).map(|name| name.to_string()));
        for sort in sorts {
            for class in sort.classes {
                for record in layout.all(*class) {
                    let mut about = match sort.tell { Some(tell) => tell(&record, &words), None => record.json(&words)? };
                    if about.is_null() { continue; }
                    in_long_words(&mut about, long);
                    about["file"] = path.into();
                    found.lines.entry(sort.name).or_default().push(about.to_string());
                    if let Some(draw) = sort.draw { draw(&record, found.sketches.entry(sort.name).or_default()); }
                }
            }
        }
        if sorts.iter().any(|sort| sort.classes == [ROAD_NODE]) {
            found.roads = Net::roads(&layout, ROAD_NODE, ROAD_LINK);
            found.pavements = Net::pavements(&layout, PAVEMENT_NODE, PAVEMENT_LINK);
        }
        Ok(found)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn join(&mut self, other: Survey) {
        for (name, lines) in other.lines { self.lines.entry(name).or_default().extend(lines); }
        for (name, sketch) in other.sketches { self.sketches.entry(name).or_default().join(sketch); }
        self.roads.join(other.roads);
        self.pavements.join(other.pavements);
    }

    /// All sorts of which there is something.
    pub fn topics(mut self) -> Result<Vec<Topic>> {
        for (name, net) in [("road_links", &self.roads), ("pavement_links", &self.pavements)] {
            if self.lines.contains_key(name) { net.draw(self.sketches.entry(name).or_default()); }
        }
        self.lines.into_iter().map(|(name, mut lines)| {
            // the files are read many at a time, in no order of their own
            lines.sort_unstable();
            let sketch = self.sketches.remove(name).filter(|sketch| !sketch.is_empty());
            let model = sketch.map(|sketch| shapes::glb(name, sketch.parts())).transpose()?;
            Ok(Topic { name, lines, model })
        }).collect()
    }
}

/// Puts the names of models and pictures where their long hashes are.
fn in_long_words(value: &mut Value, long: &dyn Fn(u64) -> Option<String>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| in_long_words(item, long)),
        Value::Object(members) => members.values_mut().for_each(|member| in_long_words(member, long)),
        Value::String(text) if text.len() == 18 && text.starts_with("0x") => {
            if let Some(name) = u64::from_str_radix(&text[2..], 16).ok().and_then(long) { *text = name; }
        }
        Value::Number(number) => {
            // smaller ones are numbers
            if let Some(name) = number.as_u64().filter(|number| *number > 1 << 40).and_then(long) { *value = name.into(); }
        }
        _ => {}
    }
}

type Point = [f32; 3];

fn point(record: &Record, member: u32) -> Option<Point> {
    record.get(member)
}

fn at<T: nyxara_core::resource::Value>(record: &Record, place: usize) -> Option<T> {
    nyxara_core::resource::value(record.bytes, place)
}

/// Something with a middle, a turn and its whole size.
fn case(record: &Record, [middle, turn, size]: [u32; 3], degrees: bool, part: &str, sketch: &mut Sketch) {
    let (Some(middle), Some(size)) = (point(record, middle), point(record, size)) else { return };
    let turn = point(record, turn).unwrap_or_default().map(|angle| if degrees { angle.to_radians() } else { angle });
    sketch.turned_block(part, middle, turned(turn), size.map(|side| side / 2.0));
}

fn road_edge(edge: &Record, sketch: &mut Sketch) {
    let [Some(from), Some(to)] = [0, 0x0C].map(|place| at::<Point>(edge, place)) else { return };
    let up = |point: Point| [point[0], point[1], point[2] + 0.4];
    sketch.between("edge", &[from, up(from), to, up(to)]);
}

/// The ground of a junction: a net of heights.
fn junction(junction: &Record, sketch: &mut Sketch) {
    let wide = |member: &str| junction.get::<i32>(id(member)).map(|number| number as f32 / 32.0);
    let (Some(x), Some(y), Some(top), Some(bottom)) = (wide("MinX"), wide("MinY"), junction.get::<i16>(id("MaxZ")), junction.get::<i16>(0xDF2C_F7FF)) else { return };
    let (Some(first), Some([across, up])) = (at::<u16>(junction, 0x12), at::<[u8; 2]>(junction, 0x14)) else { return };
    let (first, across, up) = (first as usize, across as usize, up as usize);
    let Some(heights) = junction.layout.all(0x0FC3_6CB7).next().map(|region| region.bytes(id("HeightSamples"))) else { return };
    let Some(heights) = heights.get(first..first + across * up) else { return };
    if across < 2 || up < 2 { return; }
    let (top, bottom) = (top as f32 / 16.0, bottom as f32 / 16.0);
    // the heights are 2 m apart
    let points: Vec<Point> = heights.iter().enumerate().map(|(n, height)| [x + 2.0 * (n % across) as f32, y + 2.0 * (n / across) as f32, bottom + (top - bottom) * *height as f32 / 255.0]).collect();
    let triangles: Vec<[u32; 3]> = (0..(up - 1) * across).filter(|n| n % across < across - 1).flat_map(|n| { let [a, b] = [n as u32, (n + across) as u32]; [[a, a + 1, b], [a + 1, b + 1, b]] }).collect();
    sketch.mesh("junction", &points, &triangles);
}

fn station(station: &Record, sketch: &mut Sketch) {
    if let Some(place) = point(station, id("Position")).or_else(|| point(station, id("vPosition"))) { sketch.mark("station", place, 0.0, 4.0); }
}

fn car_park(park: &Record, sketch: &mut Sketch) {
    const CASE: [&str; 3] = ["vPosition", "vOrientation", "vScale"];
    case(park, CASE.map(id), false, "car park", sketch);
    for zone in park.list(id("ParkingZones")) {
        let (Some(middle), Some(radius), Some(long)) = (point(&zone, id("vCenter")), zone.get::<f32>(id("fRadius")), zone.get::<f32>(id("fArcLength"))) else {
            case(&zone, CASE.map(id), false, "row", sketch);
            continue;
        };
        if !(radius.abs() > 0.1) { continue; }
        // a bend: from its first direction so far along the circle
        let (from, clock) = (zone.get::<f32>(id("fHeading")).unwrap_or(0.0), zone.get::<u8>(0xAC42_AFA2) == Some(1));
        let whole = (long / radius.abs()).abs().min(std::f32::consts::TAU) * if clock { -1.0 } else { 1.0 };
        let deep = point(&zone, id("vScale")).map_or(5.0, |size| size[1].abs()) / 2.0;
        let line: Vec<Point> = (0..=16).map(|step| from + whole * step as f32 / 16.0).map(|angle| [middle[0] + radius * angle.cos(), middle[1] + radius * angle.sin(), middle[2]]).collect();
        sketch.band("bend", &line, |_| [deep; 2]);
    }
    for way in park.list(id("Entrances")) {
        if let Some(place) = point(&way, id("vPosition")) { sketch.mark("way in", place, 0.0, 1.5); }
    }
}

fn lift(shaft: &Record, sketch: &mut Sketch) {
    let stops: Vec<(Point, f32)> = shaft.list(0xD1DD_65AA).iter().filter_map(|stop| Some((point(stop, id("Position"))?, point(stop, 0x38D2_B66E).unwrap_or_default()[2]))).collect();
    for (place, turn) in &stops { sketch.turned_block("stop", [place[0], place[1], place[2] + 1.2], turned([0.0, 0.0, turn.to_radians()]), [1.0, 1.0, 1.2]); }
    for pair in stops.windows(2) { sketch.rod("shaft", pair[0].0, pair[1].0, 0.15); }
}

fn scenario(spot: &Record, sketch: &mut Sketch) {
    if let Some([x, y, z, turn]) = at::<[f32; 4]>(spot, 0x30) { sketch.mark("place", [x, y, z], turn, 0.5); }
}

fn cluster(group: &Record, sketch: &mut Sketch) {
    if let Some([x, y, z, radius]) = at::<[f32; 4]>(group, 0x20) { sketch.ball("group", [x, y, z], turned([0.0; 3]).map(|axis| axis.map(|number| number * radius))); }
}

fn cover(spot: &Record, sketch: &mut Sketch) {
    let Some(place) = point(spot, id("vPos")) else { return };
    let (turn, high) = (spot.get::<f32>(id("Direction")).unwrap_or(0.0).to_radians(), spot.get::<f32>(id("fCoverHeight")).unwrap_or(1.0).clamp(0.2, 4.0));
    sketch.mark(if high < 1.3 { "low" } else { "high" }, place, turn, high / 2.0);
}

/// There are so many of them that only what is needed to hide behind one is told.
fn cover_about(spot: &Record, words: Words) -> Value {
    let Ok(Value::Object(mut about)) = spot.json(words) else { return Value::Null };
    about.retain(|name, _| ["vPos", "Direction", "fCoverHeight", "Usage", "Height", "Flags"].contains(&name.as_str()));
    about.into()
}

/// A piece of water: a whole one, or half of one with its right angle in one of its corners.
fn water(piece: &Record, sketch: &mut Sketch) {
    let [Some(west), Some(south), Some(east), Some(north)] = ["minX", "minY", "maxX", "maxY"].map(|side| piece.get::<i16>(id(side)).map(f32::from)) else { return };
    let height = piece.get::<f32>(id("z")).unwrap_or(0.0);
    let corners = [[west, south, height], [east, south, height], [east, north, height], [west, north, height]];
    let half: &[[u32; 3]] = match piece.get::<u8>(id("Type")) {
        Some(1) => &[[0, 1, 3]],
        Some(2) => &[[3, 0, 2]],
        Some(3) => &[[2, 3, 1]],
        Some(4) => &[[1, 2, 0]],
        _ => &[[0, 1, 2], [0, 2, 3]],
    };
    sketch.mesh(if piece.get::<u8>(id("IsInvisible")) == Some(1) { "water that is not seen" } else { "water" }, &corners, half);
}

/// What hides the things behind it: a box, or a mesh whose corners and then triangles are in one block.
fn occluder(one: &Record, sketch: &mut Sketch) {
    if one.class == 0x3A28_2E1D {
        let read = |place: usize| at::<Point>(one, place);
        let (Some(low), Some(high), Some(x), Some(y), Some(z)) = (read(0), read(0x10), read(0x20), read(0x30), read(0x40)) else { return };
        let half = [0, 1, 2].map(|k| (high[k] - low[k]) / 2.0);
        let own = [0, 1, 2].map(|k| (high[k] + low[k]) / 2.0);
        let middle = [0, 1, 2].map(|k| own[0] * x[k] + own[1] * y[k] + own[2] * z[k]);
        return sketch.turned_block("box", middle, [x, y, z], half);
    }
    let (Some(link), Some([length, triangles])) = (at::<u64>(one, 0x28), at::<[u16; 2]>(one, 0x30)) else { return };
    let Some((_, bytes)) = one.layout.resolve(link) else { return };
    let (length, triangles) = (length as usize, triangles as usize);
    let (Some(points), Some(corners)) = (bytes.get(..length), bytes.get(length..length + 3 * triangles)) else { return };
    let points: Vec<Point> = nyxara_core::resource::values(points).collect();
    let corners: Vec<[u32; 3]> = corners.chunks_exact(3).map(|corner| [corner[0], corner[1], corner[2]].map(u32::from)).collect();
    sketch.mesh("mesh", &points, &corners);
}

/// The room that a picture of the surroundings is for. Those of rooms are placed as in the room.
fn reflection(probe: &Record, sketch: &mut Sketch) {
    let (Some(low), Some(high)) = (point(probe, 0x9847_4238), point(probe, 0xEA55_969B)) else { return };
    let turn = probe.get::<[f32; 4]>(0x77DD_4010).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    sketch.turned_block("room", [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0), spun(turn), [0, 1, 2].map(|k| (high[k] - low[k]) / 2.0));
}

fn zone(node: &Record, sketch: &mut Sketch) {
    let sorts = [(0x9AF9_C1ECu32, "fog"), (0xCFA0_2B8A, "light and weather"), (0xB9A1_0BAF, "region"), (0x0AE8_664A, "named place"), (0xB24B_154C, "dirt and wet"), (0x8B25_D24B, "map floor"), (0xFDC2_142E, "people"), (0x2F40_2C50, "dispatch"), (0x8A42_CC1B, "property"), (0x512C_53E8, "tag")];
    let data = node.list(id("Components"));
    let part = sorts.iter().find(|sort| data.iter().any(|one| one.class == sort.0)).map_or("other", |sort| sort.1);
    if let Some(shape) = node.linked(id("Shape")) { solid(&shape, part, sketch, 0); }
}

fn solid(shape: &Record, part: &str, sketch: &mut Sketch, deep: usize) {
    const OBB: u32 = 0x101F_5ED6;
    const AABB: u32 = 0x6E20_15C9;
    const BALL: u32 = 0x0291_3244;
    const EGG: u32 = 0x136A_6035;
    const CAPSULE: u32 = 0x249A_5C08;
    const CYLINDER: u32 = 0xFF9B_7A19;
    const AREA: u32 = 0xFC24_FA58;
    const MANY: u32 = 0xC0FE_39FD;
    let read = |member: &str| point(shape, id(member));
    let radius = shape.get::<f32>(id("Radius")).unwrap_or(0.0);
    let axes = turned(read("Rotation").unwrap_or_default());
    let sized = |size: Point| [0, 1, 2].map(|k| axes[k].map(|number| number * size[k]));
    match shape.class {
        OBB | AABB => if let (Some(middle), Some(half)) = (read("Center"), read("Extents")) { sketch.turned_block(part, middle, axes, half) },
        BALL => if let Some(middle) = read("Center") { sketch.ball(part, middle, sized([radius; 3])) },
        EGG => if let (Some(middle), Some(radii)) = (read("Center"), read("Radii")) { sketch.ball(part, middle, sized(radii)) },
        CAPSULE | CYLINDER => if let (Some(from), Some(to)) = (read("Start"), read("End")) { sketch.rod(part, from, to, radius) },
        AREA => {
            let place = shape.layout.place(shape.class, id("Verts"));
            let corners: Vec<[f32; 2]> = place.map_or(&[][..], |place| shape.layout.list(shape.bytes, place, 8)).chunks_exact(8).filter_map(|bytes| nyxara_core::resource::value(bytes, 0)).collect();
            let low = shape.get::<f32>(0x01B4_3D17).unwrap_or(0.0);
            sketch.area(part, &corners, low, low + shape.get::<f32>(id("Height")).unwrap_or(0.0));
        }
        MANY if deep < 8 => shape.list(0xC5A0_4DC4).iter().for_each(|one| solid(one, part, sketch, deep + 1)),
        _ => {}
    }
}

/// Many of the same thing: small objects, each with a matrix, and plants, whose places are parts of a box.
const THINGS: u32 = 0xBA04_9770;
const PLANTS: u32 = 0x7C47_5B5D;

fn places(batch: &Record) -> Vec<Vec<f64>> {
    let items = |place: usize, width: usize| batch.layout.array(batch.bytes, place, width).map_or(&[][..], |found| found.1);
    let short = |number: f32| (number as f64 * 1000.0).round() / 1000.0;
    if batch.class == THINGS {
        // a row of the matrix is an axis and a part of the place
        return items(0x90, 64).chunks_exact(64).filter_map(|one| nyxara_core::resource::value::<[f32; 12]>(one, 0)).map(|m| {
            [m[3], m[7], m[11], m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]].map(short).to_vec()
        }).collect();
    }
    let (Some(low), Some(high)) = (at::<Point>(batch, 0x80), at::<Point>(batch, 0x90)) else { return Vec::new() };
    items(0x178, 16).chunks_exact(16).filter_map(|one| nyxara_core::resource::value::<[u16; 3]>(one, 0)).map(|part| (0..3).map(|k| short(low[k] + (high[k] - low[k]) * part[k] as f32 / 65535.0)).collect()).collect()
}

fn placed_about(batch: &Record, words: Words) -> Value {
    let things = batch.class == THINGS;
    let model = at::<u32>(batch, 0x44).unwrap_or(0);
    json!({
        "model": nyxara_formats::pso::named(model, words), "sort": if things { "things" } else { "plants" }, "seen_from": at::<f32>(batch, if things { 0x60 } else { 0xB8 }),
        // of a thing its place and its three axes, of a plant its place
        "places": places(batch),
    })
}

fn placed(batch: &Record, sketch: &mut Sketch) {
    let part = if batch.class == THINGS { "things" } else { "plants" };
    // plants stand so close that every eighth shows where they are
    for place in places(batch).iter().step_by(if batch.class == THINGS { 1 } else { 8 }) { sketch.mark(part, [0, 1, 2].map(|k| place[k] as f32), 0.0, 0.4); }
}

/// The lamps of a model: they are among what its description leads to.
const WITH_LAMPS: u32 = 0x82D6_FC83;

fn lamps(model: &Record, words: Words) -> Value {
    let more = model.layout.array(model.bytes, 0x90, 8).map_or(&[][..], |found| found.1);
    let lamps: Vec<Value> = nyxara_core::resource::values::<u64>(more).filter_map(|link| model.layout.resolve(link)).filter(|found| found.0 == 0x2792_2C43)
        .filter_map(|(class, bytes)| Record { layout: model.layout, class, bytes }.json(words).ok()).collect();
    if lamps.is_empty() { return Value::Null; }
    json!({ "model": nyxara_formats::pso::named(at::<u32>(model, 0x74).unwrap_or(0), words), "lamps": lamps })
}

/// A way that somebody drove or walked, with how far to the left and right it goes.
fn recording(way: &Record, sketch: &mut Sketch) {
    let points = way.list(0xF060_9B59);
    let line: Vec<Point> = points.iter().filter_map(|one| point(one, 0x3230_2F9A)).collect();
    if line.len() != points.len() { return; }
    sketch.band("way", &line, |n| [0x1560_D7B9, 0xDF12_B8CA].map(|side| points[n].get::<f32>(side).unwrap_or(0.0).abs().max(0.5)));
}

fn chase(way: &Record, sketch: &mut Sketch) {
    for piece in way.list(0xF772_A4F4) {
        let sides: Vec<Point> = piece.list(0x92EC_8EF2).iter().filter_map(|slice| Some([point(slice, 0xB938_7855)?, point(slice, 0xDC0E_7F69)?])).flatten().collect();
        sketch.between("way", &sides);
    }
}

/// Who and what stands where in each stage of a mission.
fn mission(mission: &Record, sketch: &mut Sketch) {
    let (position, turn) = (id("Position"), id("Rotation"));
    for (member, part) in [(0x6FA9_4088u32, "people"), (0x9EBC_FFD7, "vehicles"), (0xA921_7B9E, "objects"), (0x3090_C057, "more"), (0xE9DD_4DB8, "more"), (0x2679_DC22, "points"), (0x296E_1A04, "areas"), (0xDD94_1A59, "goals")] {
        for one in mission.pairs(member).iter().flat_map(|stage| stage.pairs(id("Item"))).filter_map(|pair| pair.inner(id("Item"))) {
            let Some(place) = point(&one, position) else { continue };
            match part {
                "areas" => case(&one, [position, turn, id("Scale")], true, part, sketch),
                "goals" => { let radius = one.get::<f32>(id("Radius")).unwrap_or(1.0); sketch.ball(part, place, turned([0.0; 3]).map(|axis| axis.map(|number| number * radius))) }
                _ => sketch.mark(part, place, point(&one, turn).unwrap_or_default()[2].to_radians(), 0.8),
            }
        }
    }
}

/// The areas in which people have something to do at some time of the day.
fn schedule(pack: &Record, sketch: &mut Sketch) {
    // they belong to the pack or to one of its people: every one is in this file
    let first = pack.layout.all(pack.class).next().map(|first| first.bytes.as_ptr());
    if first != Some(pack.bytes.as_ptr()) { return; }
    let [position, turn, size] = [id("Position"), 0x21DF_A0BA, id("Scale")];
    for area in pack.layout.all(0xF253_BB65) {
        let (Some(place), Some([x, y, z])) = (point(&area, position), point(&area, size)) else { continue };
        match area.get::<i32>(0x094B_07CE) {
            Some(1) => sketch.ball("area", place, [[x, 0.0, 0.0], [0.0, x, 0.0], [0.0, 0.0, x]]),
            Some(2) => sketch.rod("area", [place[0], place[1], place[2] - z / 2.0], [place[0], place[1], place[2] + z / 2.0], x.max(y)),
            _ => case(&area, [position, turn, size], true, "area", sketch),
        }
    }
}

#[cfg(test)]
mod tests;
