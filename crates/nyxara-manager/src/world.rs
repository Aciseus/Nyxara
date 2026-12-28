//! The map of the game: made once by the engine, then read piece by piece.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::archives::{Stopped, Tell};
use nyxara_manager::args;
use nyxara_manager::disk::{self, About};
use nyxara_manager::engine::Watch;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{read_json, thousands, write_json};
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FORMAT: u64 = 2;
/// Bytes that a placement takes.
const PLACE: usize = 52;
/// The tables of the map, the file of each and the bytes a row of it takes.
pub const TABLES: [(&str, &str, u64); 7] = [
    ("places", "places.bin", 52), ("lights", "lights.bin", 20), ("sets", "sets.bin", 52), ("grass", "grass.bin", 12), ("turf", "grass.idx", 64), ("roads", "roads.bin", 32), ("points", "points.bin", 16),
];
const STEPS: [(&str, &str); 5] = [
    ("open", "Building the map: opening the archives"), ("groups", "Building the map: looking for models that share a file"), ("types", "Building the map: reading what things look like"),
    ("maps", "Building the map: reading where things stand"), ("write", "Building the map: putting it together"),
];
/// Bytes of one answer.
const MOST: u64 = 64 << 20;
/// The variables of a weather that a plain picture can use.
const SKY: [&str; 5] = ["light_dir_", "sky_scattering_s", "sky_scattering_aerosol_density_scale", "ambient_sky_", "local_atmosphere_fog_density"];

/// What says of a placement that it stands in an interior.
const INSIDE: u8 = 3;

/// A row of `places.bin` or `sets.bin`.
struct Thing {
    place: [f32; 3],
    turn: [f32; 4],
    scale: [f32; 2],
    model: u32,
    file: u32,
    level: u8,
    kind: u8,
}

impl Thing {
    fn of(row: &[u8; PLACE]) -> Self {
        let four = |at: usize| [row[at], row[at + 1], row[at + 2], row[at + 3]];
        let float = |at: usize| f32::from_le_bytes(four(at));
        Self {
            place: [0, 4, 8].map(float),
            turn: [12, 14, 16, 18].map(|at| f32::from(i16::from_le_bytes([row[at], row[at + 1]])) / 32767.0),
            scale: [20, 24].map(float),
            model: u32::from_le_bytes(four(36)),
            file: u32::from_le_bytes(four(44)),
            level: row[48],
            kind: row[49],
        }
    }
}

/// What was read of the map once.
#[derive(Default)]
struct Kept {
    lines: HashMap<&'static str, Arc<Vec<String>>>,
    tiles: Option<Arc<Value>>,
    models: Option<Arc<Vec<u32>>>,
    words: Option<Arc<HashMap<String, String>>>,
    interiors: Option<Arc<Vec<Value>>>,
}

pub struct World {
    pub folder: PathBuf,
    kept: Mutex<Kept>,
}

fn rounded(number: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (number * scale).round() / scale
}

fn number_of(from: &Value, key: &str) -> String {
    from[key].as_str().unwrap_or("").to_string()
}

impl World {
    pub fn new(root: &Path) -> Self {
        Self { folder: root.join("world"), kept: Default::default() }
    }

    /// Rows of one of the tables.
    pub fn part(&self, table: &str, first: u64, count: u64) -> Result<Vec<u8>> {
        let (_, file, size) = TABLES.iter().find(|(name, ..)| *name == table).filter(|(.., size)| count > 0 && count.saturating_mul(*size) <= MOST).ok_or_else(|| anyhow!("There is nothing here."))?;
        let (path, mut data) = (self.folder.join(file), Vec::new());
        let mut file = std::fs::File::open(&path).about(&path)?;
        file.seek(SeekFrom::Start(first.saturating_mul(*size))).about(&path)?;
        file.take(count * size).read_to_end(&mut data).about(&path)?;
        Ok(data)
    }

    fn lines(&self, name: &'static str) -> Result<Arc<Vec<String>>> {
        if let Some(lines) = self.kept.lock().lines.get(name) {
            return Ok(lines.clone());
        }
        let lines = Arc::new(disk::read_text(self.folder.join(name))?.lines().map(str::to_string).collect::<Vec<_>>());
        self.kept.lock().lines.insert(name, lines.clone());
        Ok(lines)
    }

    /// A line of `models.txt` or `maps.txt`, or nothing.
    pub fn line(&self, name: &'static str, number: usize) -> Result<String> {
        Ok(self.lines(name)?.get(number).cloned().unwrap_or_default())
    }

    fn tiles(&self) -> Arc<Value> {
        self.kept.lock().tiles.get_or_insert_with(|| Arc::new(read_json(self.folder.join("tiles.json")).unwrap_or_default())).clone()
    }

    /// For every placement the number of its model.
    fn models_at(&self) -> Result<Arc<Vec<u32>>> {
        if let Some(models) = &self.kept.lock().models {
            return Ok(models.clone());
        }
        let data = disk::read(self.folder.join("places.bin"))?;
        let models = Arc::new(data.chunks_exact(PLACE).map(|row| u32::from_le_bytes([row[36], row[37], row[38], row[39]])).collect::<Vec<_>>());
        self.kept.lock().models = Some(models.clone());
        Ok(models)
    }

    /// The word behind a number of eight digits, when it is known.
    pub fn word(&self, number: &str) -> String {
        let words = self.kept.lock().words.get_or_insert_with(|| Arc::new(read_json(self.folder.join("words.json")).unwrap_or_default())).clone();
        words.get(&number.to_lowercase()).cloned().unwrap_or_default()
    }

    /// That word, or the number itself.
    fn word_or_number(&self, number: &str) -> String {
        Some(self.word(number)).filter(|word| !word.is_empty()).unwrap_or_else(|| format!("0x{}", number.to_uppercase()))
    }

    /// The name of a model. One that shares its file has only a number there, which may be a known word.
    pub fn title(&self, path: &str) -> String {
        let name = path.rsplit('/').next().unwrap_or("");
        match name.split_once('#') {
            Some((file, number)) => Some(self.word(number)).filter(|word| !word.is_empty()).unwrap_or_else(|| format!("{file} 0x{}", number.to_uppercase())),
            None => name.into(),
        }
    }

    /// Every place where a model stands, in the order they lie in the file.
    pub fn places(&self, model: u32, most: usize) -> Result<Vec<[f64; 3]>> {
        let path = self.folder.join("places.bin");
        let mut file = std::fs::File::open(&path).about(&path)?;
        self.models_at()?.iter().enumerate().filter(|(_, one)| **one == model).take(most).map(|(at, _)| {
            let mut data = [0; 12];
            file.seek(SeekFrom::Start((at * PLACE) as u64)).and_then(|_| file.read_exact(&mut data)).about(&path)?;
            Ok([0, 4, 8].map(|at| rounded(f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]).into(), 2)))
        }).collect()
    }

    pub fn about(&self) -> Value {
        let data: Value = read_json(self.folder.join("world.json")).unwrap_or_default();
        Value::Object(["places", "missing", "models", "maps", "unread", "lights", "lo", "hi"].iter().map(|key| (key.to_string(), data[*key].clone())).collect())
    }

    /// Every interior the map places, by name, with its rooms and what can be put in it.
    pub fn interiors(&self) -> Result<Arc<Vec<Value>>> {
        if let Some(found) = &self.kept.lock().interiors {
            return Ok(found.clone());
        }
        let mut found: Vec<Value> = read_json(self.folder.join("interiors.json")).unwrap_or_default();
        for (number, item) in found.iter_mut().enumerate() {
            let place = self.line("maps.txt", item["file"].as_u64().unwrap_or(u64::MAX) as usize)?;
            let place = place.rsplit('/').next().unwrap_or("").to_string();
            let name = number_of(item, "name");
            let inner = || pattern!(r"interior_(.+?)_milo_").captures(&place).map(|found| found[1].to_string());
            let title = Some(self.word(&name)).filter(|word| !word.is_empty()).or_else(inner).unwrap_or_else(|| format!("0x{}", name.to_uppercase()));
            (item["id"], item["map"], item["title"]) = (json!(number), json!(place), json!(title));
        }
        let none = |value: &Value| value.is_null() || value == &json!(0) || value.as_array().is_some_and(Vec::is_empty);
        found.sort_by_cached_key(|item| (none(&item["things"]), number_of(item, "title").starts_with("0x"), number_of(item, "title").to_lowercase()));
        let found = Arc::new(found);
        self.kept.lock().interiors = Some(found.clone());
        Ok(found)
    }

    /// The things of an interior and of its `sets`, each a first row and a count: for each the path of its model, its name, and its place,
    /// turn and size there. The middle of the interior is at 0. Then how many of them have no model.
    pub fn inside(&self, id: u64, sets: &[[u64; 2]]) -> Result<(String, Vec<Value>, usize)> {
        let all = self.interiors()?;
        let own = all.iter().find(|one| one["id"].as_u64() == Some(id)).ok_or_else(|| anyhow!("There is no such interior."))?;
        let point = |one: &Value| [0, 1, 2].map(|axis| one["at"][axis].as_f64().unwrap_or(0.0) as f32);
        let (at, file) = (point(own), own["file"].as_u64().unwrap_or(u64::MAX));
        // most map files place one interior. Where there are more, a thing belongs to the nearest one
        let others: Vec<[f32; 3]> = all.iter().filter(|one| one["file"].as_u64() == Some(file) && one["id"] != own["id"] && one["things"].as_u64() > Some(0)).map(point).collect();
        let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum::<f32>();
        let mut rows = Vec::new();
        let path = self.folder.join("places.bin");
        let mut table = std::io::BufReader::with_capacity(PLACE << 14, std::fs::File::open(&path).about(&path)?);
        let mut row = [0; PLACE];
        while own["things"].as_u64() > Some(0) && table.read_exact(&mut row).is_ok() {
            let thing = Thing::of(&row);
            if thing.kind == INSIDE && u64::from(thing.file) == file && !others.iter().any(|other| far(thing.place, *other) < far(thing.place, at)) { rows.push(thing); }
        }
        let known: Vec<[u64; 2]> = own["sets"].as_array().into_iter().flatten().filter_map(|set| Some([set[1].as_u64()?, set[2].as_u64()?])).collect();
        for set in sets {
            if !known.contains(set) { bail!("This interior has no such set."); }
            let [first, count] = *set;
            if count > 0 { rows.extend(self.part("sets", first, count)?.chunks_exact(PLACE).map(|row| Thing::of(row.try_into().unwrap_or(&[0; PLACE])))); }
        }
        // what is seen from far away stands there a second time
        rows.retain(|thing| matches!(thing.level, 0 | 5));
        let count = rows.len();
        let things = rows.into_iter().map(|thing| {
            let path = self.line("models.txt", thing.model as usize)?;
            let place: [f32; 3] = std::array::from_fn(|axis| thing.place[axis] - at[axis]);
            Ok((!path.is_empty()).then(|| json!({"name": self.title(&path).split('.').next(), "path": path, "place": place, "turn": thing.turn, "scale": thing.scale})))
        }).collect::<Result<Vec<_>>>()?;
        let things: Vec<Value> = things.into_iter().flatten().collect();
        let missing = count - things.len();
        Ok((number_of(own, "title"), things, missing))
    }

    /// The interiors the way the window lists them.
    pub fn interior_rows(&self) -> Result<Vec<Value>> {
        let named = |row: &Value| { let mut row = row.as_array().cloned().unwrap_or_default(); if let Some(first) = row.first_mut() { *first = self.word_or_number(first.as_str().unwrap_or("")).into(); } Value::Array(row) };
        let list = |rows: &Value| rows.as_array().into_iter().flatten().map(named).collect::<Vec<_>>();
        Ok(self.interiors()?.iter().map(|item| json!({
            "id": item["id"], "n": item["title"], "at": item["at"], "map": item["map"], "things": item["things"], "rooms": list(&item["rooms"]), "sets": list(&item["sets"]),
        })).collect())
    }
}

impl Manager {
    /// Changes when the game's archives or the known names do.
    fn world_stamp(&self) -> Result<Value> {
        // the game's own archives; mods keep copies in folders beside them
        let own = |name: &str| pattern!(r"^(pack/.+|[^/]+)\.rpf$").is_match(&name.to_lowercase());
        let sizes: Vec<String> = self.loose_files()?.into_iter().filter(|(item, _)| own(&item.name)).map(|(item, _)| format!("{}:{}", item.name, item.size)).collect();
        Ok(json!([FORMAT, self.game_folder()?, sizes, disk::size(&self.archives.names).unwrap_or(0)]))
    }

    pub fn world_ready(&self) -> bool {
        let folder = &self.world.folder;
        let kept = || -> Option<Value> { serde_json::from_str(read_json::<Value>(folder.join("about.json"))?["stamp"].as_str()?).ok() };
        folder.join("world.json").is_file() && kept().is_some_and(|kept| self.world_stamp().is_ok_and(|now| now == kept))
    }

    pub fn build_world(&self, tell: Tell, stopped: Stopped) -> Result<Value> {
        let (folder, new, stamp) = (&self.world.folder, self.world.folder.with_file_name("world.new"), self.world_stamp()?);
        disk::remove_tree(&new)?;
        let hears = |line: &str| if let Some(found) = pattern!(r"^step (\w+) (\d+) (\d+)$").captures(line) {
            let [done, whole] = [2, 3].map(|at| found[at].parse::<u64>().unwrap_or(0));
            if let Some((_, text)) = STEPS.iter().find(|(name, _)| *name == &found[1]) {
                let far = if whole > 0 { format!(", {} of {}", thousands(done), thousands(whole)) } else { String::new() };
                tell(&format!("{text}{far}"), if whole > 0 { done as f64 / whole as f64 } else { -1.0 });
            }
        };
        let make = || {
            self.run_engine(args!["world", ".", "--out", &new], Watch { on_line: Some(&hears), stopped: Some(stopped), limit: 0 })?;
            write_json(new.join("weather.json"), &self.weathers())?;
            write_json(new.join("about.json"), &json!({"stamp": stamp.to_string()}))?;
            let mut kept = self.world.kept.lock();
            disk::remove_tree(folder)?;
            disk::rename(&new, folder)?;
            *kept = Kept::default();
            Ok(())
        };
        let made = make();
        let _ = disk::remove_tree(&new);
        made.map(|_| self.world.about())
    }

    /// The model with this number, as the graphics card takes it.
    pub fn world_mesh(&self, number: usize) -> Result<Vec<u8>> {
        let path = self.world.line("models.txt", number)?;
        if path.is_empty() {
            bail!("This part has no model of its own.");
        }
        self.ask_engine("mesh", json!({"path": path}))
    }

    /// Collision or navigation meshes of one square of 512 m, counted from the middle of the world.
    pub fn world_layer(&self, kind: &str, x: i64, y: i64) -> Result<Vec<u8>> {
        let tiles = self.world.tiles();
        let paths: Vec<Value> = if kind == "nav" {
            (0..4).flat_map(|across| (0..4).map(move |up| format!("{},{}", x * 4 + 256 + across, y * 4 + 256 + up))).map(|key| tiles["nav"][key].clone()).collect()
        } else {
            let side = |at: i64, over: char, under: char| if at >= 0 { format!("{over}{:02}", at + 1) } else { format!("{under}{:02}", -at) };
            tiles["solid"][format!("{}_{}", side(y, 'n', 's'), side(x, 'e', 'w'))].as_array().cloned().unwrap_or_default()
        };
        let paths: Vec<Value> = paths.into_iter().filter(|path| path.as_str().is_some_and(|path| !path.is_empty())).collect();
        self.ask_engine("layer", json!({"kind": kind, "paths": paths}))
    }

    /// Models of the map whose name holds the words, each with one place where it stands.
    pub fn world_find(&self, words: &str, most: usize) -> Result<Vec<Value>> {
        let words = words.trim().to_lowercase();
        if words.is_empty() || !self.world_ready() {
            return Ok(Vec::new());
        }
        let (lines, models) = (self.world.lines("models.txt")?, self.world.models_at()?);
        let fits = |path: &str| path.rsplit('/').next().unwrap_or("").to_lowercase().contains(&words) || path.contains('#') && path.ends_with(&words) && words.len() == 8;
        let mut result = Vec::new();
        for (number, path) in lines.iter().enumerate().filter(|(_, path)| fits(path)).take(most) {
            let count = models.iter().filter(|&&one| one as usize == number).count();
            if let Some(at) = self.world.places(number as u32, 1)?.first() {
                result.push(json!({"m": number, "n": self.world.title(path), "path": path, "at": at, "count": count}));
            }
        }
        Ok(result)
    }

    /// The game's own weathers: how each lights the world, for the hours it gives. Empty when they can't be read.
    fn weathers(&self) -> Vec<Value> {
        let read = |path: &str| self.run_task(args!["cat", path]).ok().map(|data| String::from_utf8_lossy(&data).trim_start_matches('\u{feff}').to_string());
        let (Some(times), Some(list)) = (read("common.rpf/data/levels/americas/time.xml"), read("common.rpf/data/levels/americas/weather.xml")) else { return Vec::new() };
        let hours: Vec<f64> = pattern!(r#"<sample [^>]*hour="([\d.]+)""#).captures_iter(&times).filter_map(|found| found[1].parse().ok()).collect();
        let list = list.split("</WeatherTimeCycleFileNames>").next().unwrap_or("");
        let mut result = Vec::new();
        for found in pattern!(r"(?i)<Item>\s*COMMON:/(\S+?\.xml)\s*</Item>").captures_iter(list) {
            let file = found[1].to_lowercase();
            if file.contains("calibration") {
                continue;                                // no weather, but a test of the picture
            }
            let Some(text) = read(&format!("common.rpf/{file}")) else { continue };
            let whole = text.split_once(r#"<region name="GLOBAL">"#).map_or("", |(_, rest)| rest).split("</region>").next().unwrap_or("");
            let values: HashMap<&str, Vec<f64>> = pattern!(r"<(\w+)>([^<]+)</(\w+)>").captures_iter(whole).filter(|row| row[1] == row[3] && SKY.iter().any(|start| row[1].starts_with(start)))
                .map(|row| (row.get(1).map_or("", |name| name.as_str()), row[2].split_whitespace().filter_map(|part| part.parse().ok()).collect())).collect();
            let one = |name: &str, rest: f64| -> Vec<f64> {
                let row = values.get(name).filter(|row| !row.is_empty()).cloned().unwrap_or_else(|| vec![rest]);
                (0..hours.len()).map(|at| rounded(row[at.min(row.len() - 1)], 5)).collect()
            };
            let colour = |name: &str| ["r", "g", "b"].map(|part| one(&format!("{name}_{part}"), 1.0));
            let cover = pattern!(r"<cloud_cover>\s*([\d.]+)").captures(&text).and_then(|found| found[1].parse::<f64>().ok()).unwrap_or(0.0);
            let name = file.rsplit('/').next().unwrap_or("").trim_end_matches(".xml").to_string();
            let mut weather = Map::from_iter([("name".to_string(), json!(name.strip_prefix("w_").unwrap_or(&name))), ("hours".into(), json!(hours)), ("clouds".into(), json!(cover))]);
            for (key, name) in [("light", "light_dir_col"), ("sun", "sky_scattering_sun_col"), ("sky", "sky_scattering_sky_col"), ("ambient", "ambient_sky_color_mult")] {
                weather.insert(key.into(), json!(colour(name)));
            }
            for (key, name, rest) in [("lit", "light_dir_mult", 1.0), ("glow", "sky_scattering_sun_intensity_multiplier", 1.0), ("shade", "ambient_sky_intensity", 0.3),
                                      ("haze", "sky_scattering_aerosol_density_scale", 1.0), ("fog", "local_atmosphere_fog_density", 0.0003)] {
                weather.insert(key.into(), json!(one(name, rest)));
            }
            result.push(Value::Object(weather));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::world::*;

    fn row(place: [f32; 3], model: u32, file: u32, level: u8, kind: u8) -> Vec<u8> {
        let mut row: Vec<u8> = place.iter().flat_map(|number| number.to_le_bytes()).collect();
        row.extend([0i16, 0, 0, 32767].iter().flat_map(|number| number.to_le_bytes()));
        row.extend([1f32, 1.0, 50.0, 0.0].iter().flat_map(|number| number.to_le_bytes()));
        row.extend([model, 7, file].iter().flat_map(|number| number.to_le_bytes()));
        row.extend([level, kind, 0, 0]);
        row
    }

    #[test]
    fn what_stands_in_an_interior() {
        let folder = nyxara_manager::disk::Box::new(&std::env::temp_dir(), "nyxara-world").unwrap();
        let world = World::new(&folder);
        disk::make_dir(&world.folder).unwrap();
        let write = |name: &str, bytes: &[u8]| disk::write(&world.folder.join(name), bytes).unwrap();
        // two bars that one map file places, and a shop of another; a chair of each, one that stands on the street, and one seen from far away
        write("interiors.json", br#"[{"name":"00000001","at":[100,0,10],"file":0,"things":2,"sets":[["00000009",1,2]]},{"name":"00000002","at":[200,0,10],"file":0,"things":1,"sets":[]},{"name":"00000003","at":[101,0,10],"file":1,"things":1}]"#);
        write("words.json", br#"{"00000001":"bar"}"#);
        write("maps.txt", b"levels.rpf/bars\nlevels.rpf/shop\n");
        write("models.txt", b"props.rpf/chair.zdr\nprops.rpf/more.zdd#00000001\n");
        let near = [row([102.0, 1.0, 10.0], 0, 0, 0, 3), row([198.0, 0.0, 10.0], 0, 0, 0, 3), row([101.0, 0.0, 10.0], 0, 1, 0, 3), row([103.0, 0.0, 10.0], 0, 0, 0, 0), row([102.0, 1.0, 10.0], 0, 0, 1, 3), row([99.0, 0.0, 10.0], u32::MAX, 0, 5, 3)];
        write("places.bin", &near.concat());
        write("sets.bin", &[row([0.0; 3], 0, 0, 0, 3), row([100.0, 5.0, 12.0], 1, 0, 0, 3), row([0.0; 3], 0, 0, 1, 3)].concat());

        let (title, things, missing) = world.inside(0, &[]).unwrap();
        assert_eq!((&title[..], things.len(), missing), ("bar", 1, 1));
        assert_eq!(things[0], json!({ "name": "chair", "path": "props.rpf/chair.zdr", "place": [2.0, 1.0, 0.0], "turn": [0.0, 0.0, 0.0, 1.0], "scale": [1.0, 1.0] }));
        let (_, things, _) = world.inside(0, &[[1, 2]]).unwrap();
        assert_eq!((things.len(), &things[1]["place"], &things[1]["name"]), (2, &json!([0.0, 5.0, 2.0]), &json!("bar")));
        assert_eq!(world.inside(1, &[]).unwrap().1.len(), 1);
        assert!(world.inside(0, &[[0, 3]]).is_err() && world.inside(9, &[]).is_err());
    }
}
