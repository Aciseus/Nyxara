//! Characters, what they wear, and how they move: the lists behind the character and cutscene pages.

use nyxara_core::error::{bail, Result};
use nyxara_manager::disk;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{natural, read_json, write_json};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

const FORMAT: u64 = 4;
const SCENES: &str = "/anim/cinematic/anim/";
const STAGINGS: &str = "/anim/cinematic/animscene/";
const PLAYERS: [(&str, &str); 2] = [("player_story000_00", "Lucia"), ("player_story000_01", "Jason")];
/// The first letters of a garment's name say what it is.
const SLOTS: [(&str, &[&str]); 5] = [
    ("shoes", &["shoes", "boots"]),
    ("outer", &["jacket", "coat", "gilet", "cape", "armortorso"]),
    ("full", &["dress", "fullbody", "swimsuit", "bodysuit", "lingerie", "costume"]),
    ("bottom", &["pants", "shorts", "skirt", "basebottoms", "undies"]),
    ("top", &["shirt", "tshirt", "tanktop", "sweatshirt", "hoodie", "basetops", "bodice", "vest", "brabalcony", "brabikini", "brabondage", "brabustier", "brafullcup", "brasports", "brastrapless", "bratriangle"]),
];

/// A character as the engine lists it: name, looks, fullest look, whose head, skeleton.
type Person = (String, u64, u64, Option<String>, Option<String>);

#[derive(Default)]
pub struct Stage {
    people: Mutex<Option<(PathBuf, Arc<Vec<Person>>)>>,
    things: Mutex<Option<((PathBuf, u64), Arc<HashMap<String, String>>)>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PersonRow {
    pub id: String,
    pub n: String,
    pub g: &'static str,
    pub looks: u64,
    pub full: u64,
}

fn slot_of(name: &str) -> &'static str {
    SLOTS.iter().find(|(_, starts)| starts.iter().any(|start| name.starts_with(start))).map_or("", |(slot, _)| slot)
}

/// nate_bozer as Nate Bozer.
fn spoken(name: &str) -> String {
    let capital = |part: &str| { let mut letters = part.chars(); letters.next().map(|first| first.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default() };
    name.split('_').filter(|part| !part.is_empty()).map(capital).collect::<Vec<_>>().join(" ")
}

fn player(name: &str) -> Option<&'static str> {
    PLAYERS.iter().find(|(id, _)| *id == name).map(|(_, name)| *name)
}

/// A character as the window lists it.
fn person_row((name, looks, full, head, frame): &Person) -> PersonRow {
    let number = pattern!(r"^[0-9a-f]{16}$").is_match(name);
    let (g, n) = if let Some(title) = player(name) {
        ("story", title.into())
    } else if let Some(rest) = name.strip_prefix("cs_") {
        ("story", spoken(rest))
    } else if name.starts_with("cr") {
        ("animals", name.clone())
    } else {
        let title = match head.as_deref().filter(|head| !head.is_empty()) {
            Some(head) if number => spoken(head),
            _ if number => format!("0x{}", name.to_uppercase()),
            _ => name.clone(),
        };
        (if frame.as_deref().unwrap_or("").contains("female") { "women" } else { "men" }, title)
    };
    PersonRow { id: name.clone(), n, g, looks: *looks, full: *full }
}

/// The 32-bit number that the game's files have for a name (Jenkins, one letter at a time).
pub fn number(name: &str) -> u32 {
    let mix = name.to_lowercase().bytes().fold(0u32, |value, letter| { let value = value.wrapping_add(letter.into()).wrapping_mul(1025); value ^ value >> 6 }).wrapping_mul(9);
    (mix ^ mix >> 11).wrapping_mul(32769)
}

/// Who plays in a cutscene. The scene's own file says it; where it is silent, only a character with that very name will do. Nobody
/// stands in for anybody.
struct Cast {
    ids: HashSet<String>,
    named: HashMap<String, String>,
}

/// The number of a clip, and the character or the model it moves.
type Said = (u64, String);

impl Cast {
    fn new(people: &[Person]) -> Self {
        let ids: HashSet<String> = people.iter().map(|person| person.0.clone()).collect();
        let mut named: HashMap<String, String> = ids.iter().filter_map(|id| Some((id.strip_prefix("cs_")?.replace('_', ""), id.clone()))).collect();
        named.extend(PLAYERS.iter().filter(|(id, _)| ids.contains(*id)).map(|(id, name)| (name.to_lowercase(), id.to_string())));
        Self { ids, named }
    }

    /// The character for each clip that moves one.
    fn of(&self, clips: &[&str], people: &[Said]) -> BTreeMap<String, String> {
        let (said, mut found): (HashMap<u64, &String>, _) = (people.iter().map(|(number, one)| (*number, one)).collect(), BTreeMap::new());
        for clip in clips {
            let bare = clip.split('^').next().unwrap_or("").to_lowercase();
            let short = pattern!(r"^(cs|css|cts)_").replace(&bare, "").replace('_', "");
            let one = [said.get(&u64::from(number(clip))).copied(), Some(&bare), self.named.get(&short)].into_iter().flatten().find(|one| self.ids.contains(*one));
            if let Some(one) = one { found.insert(clip.to_string(), one.clone()); }
        }
        // somebody whom no clip has claimed, and one clip with the first of their names: brian is cs_brian_heder
        let free: HashSet<&String> = people.iter().map(|(_, one)| one).filter(|one| self.ids.contains(*one) && !found.values().any(|taken| taken == *one)).collect();
        for clip in clips.iter().filter(|clip| !found.contains_key(**clip)).collect::<Vec<_>>() {
            let start = format!("cs_{}_", clip.to_lowercase());
            let like: Vec<&&String> = free.iter().filter(|one| one.starts_with(&start)).collect();
            if let [one] = like[..] { found.insert(clip.to_string(), one.to_string()); }
        }
        found
    }
}

/// When a camera films, from and to, its number, and which second of its movement comes first.
type Shot = (f64, f64, u64, f64);

fn rounded(number: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (number * scale).round() / scale
}

/// The shots with the names of the cameras' clips.
fn shots_of(shots: &[Shot], cameras: &HashMap<u64, &str>) -> Vec<(f64, f64, String, f64)> {
    shots.iter().filter_map(|&(from, to, camera, at)| Some((rounded(from, 4), rounded(to, 4), cameras.get(&camera)?.to_string(), rounded(at, 4)))).collect()
}

/// What the file of a scene says about one section.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
struct Staging {
    people: Vec<Said>,
    things: Vec<Said>,
    shots: Vec<Shot>,
    /// The number of a clip, and from when to when one does not see what it moves.
    hidden: Vec<(u64, f64, f64)>,
    /// The number of a clip, a second of it, and where who it moves is then.
    stands: Vec<(u64, f64, [f64; 3])>,
    origin: Option<Vec<f64>>,
}

/// A clip: its name, something the window does not need, and how long each piece of it is.
type Clip = (String, Value, Vec<f64>);

/// The model that a clip is named after. The first vehicle of a recording is `polmav^0_0`, but `water_decal_01` is a model of its own.
fn model_of(clip: &str, models: &HashMap<String, String>) -> String {
    models.get(clip).or_else(|| models.get(pattern!(r"(\^\d+)?(_\d+)?$").replace(clip, "").as_ref())).cloned().unwrap_or_default()
}

/// The end of the name of a clip with the steering and the pedals of a drive. The way of the vehicle has the same name without it.
const STEERS: &str = "_input";

/// Clips that only steer get the model of the vehicle that they steer.
fn drives(rows: &mut [(String, f64, String, String)]) {
    let ways: HashMap<String, String> = rows.iter().filter(|row| row.2 == "thing" && !row.3.is_empty()).map(|row| (row.0.clone(), row.3.clone())).collect();
    for row in rows.iter_mut().filter(|row| row.2 == "input") {
        row.3 = row.0.strip_suffix(STEERS).and_then(|way| ways.get(way)).cloned().unwrap_or_default();
    }
}

/// The scenes in clip dictionaries. A scene has sections (p1, p2 …), which are files of their own and play one after the other.
fn scenes_of(paths: &[String], clips: &[Vec<Clip>], stagings: &HashMap<String, Staging>, cast: &Cast, models: &HashMap<String, String>) -> Vec<Value> {
    let mut found: BTreeMap<String, Vec<(String, &String, &Vec<Clip>)>> = BTreeMap::new();
    for (path, inside) in paths.iter().zip(clips).filter(|(_, inside)| !inside.is_empty()) {
        let name = path.rsplit('/').next().unwrap_or("");
        let Some(stem) = pattern!(r"(?i)^cin@(.+)\.[a-z]cd$").captures(name).map(|found| found[1].to_string()) else { continue };
        let part = pattern!(r"(?i)_p\d").find_at(&stem, stem.chars().next().map_or(0, char::len_utf8)).map(|found| found.start());
        let (scene, part) = part.map_or((stem.as_str(), ""), |at| (&stem[..at], &stem[at + 1..]));
        found.entry(scene.into()).or_default().push((part.into(), path, inside));
    }
    let nothing = Staging::default();
    let mut result: Vec<(String, Value)> = found.into_iter().map(|(scene, mut sections)| {
        sections.sort_by_cached_key(|(part, ..)| natural(part));
        let (mut everybody, mut whole) = (HashSet::new(), 0.0);
        let rows: Vec<Value> = sections.into_iter().map(|(part, path, inside)| {
            let name = path.rsplit('/').next().unwrap_or("");
            let key = name.split_once('@').map_or("", |(_, rest)| rest).rsplit_once('.').map_or("", |(stem, _)| stem).to_lowercase();
            let staging = stagings.get(&key).unwrap_or(&nothing);
            let names: Vec<&str> = inside.iter().map(|clip| clip.0.as_str()).collect();
            // not all cameras of the scene are called so, and somebody in it can have a camera in their hand
            let films = |name: &str| name.starts_with("rs_camera") || staging.shots.iter().any(|shot| shot.2 == u64::from(number(name)));
            let cameras: HashMap<u64, &str> = names.iter().filter(|name| films(name)).map(|name| (number(name).into(), *name)).collect();
            // `raul^1_s_gameflow_kill` is how Raul moves instead if the story went another way: only one of them is there at a time
            let instead = |name: &str| pattern!(r"(?i)^(.+?)\^\d+_s_[a-z]").captures(name).is_some_and(|of| names.iter().any(|other| other.eq_ignore_ascii_case(&of[1])));
            let bodies: Vec<&str> = names.iter().copied().filter(|name| !films(name) && !name.ends_with("_face") && !instead(name)).collect();
            let who = cast.of(&bodies, &staging.people);
            // the scene's file says which model a clip moves; where it does not, the clip may be called like one
            let said: HashMap<u64, &String> = staging.things.iter().filter_map(|(clip, model)| Some((*clip, models.get(&model.to_lowercase())?))).collect();
            let model = |name: &str| said.get(&u64::from(number(name))).copied().or_else(|| models.get(&name.split('^').next()?.to_lowercase()));
            let things: BTreeMap<&str, &String> = bodies.iter().filter(|name| !who.contains_key(**name)).filter_map(|name| Some((*name, model(name)?))).collect();
            let mut hidden: BTreeMap<&str, Vec<(f64, f64)>> = BTreeMap::new();
            for name in who.keys().map(|name| &name[..]).chain(things.keys().copied()) {
                let times: Vec<(f64, f64)> = staging.hidden.iter().filter(|(clip, ..)| *clip == u64::from(number(name))).map(|(_, from, to)| (rounded(*from, 4), rounded(*to, 4))).collect();
                if let Some(name) = bodies.iter().find(|body| **body == name).filter(|_| !times.is_empty()) { hidden.insert(name, times); }
            }
            let stand = |name: &String| staging.stands.iter().find(|stand| stand.0 == u64::from(number(name))).map(|(_, second, [x, y, z])| (name.clone(), [*second, *x, *y, *z].map(|value| rounded(value, 4))));
            let stands: BTreeMap<String, [f64; 4]> = who.keys().filter_map(stand).collect();
            let mut gone: Vec<&str> = bodies.iter().copied().filter(|name| !who.contains_key(*name) && !things.contains_key(name)).collect();
            gone.sort();
            let sum = |pieces: &Vec<f64>| pieces.iter().sum::<f64>();
            let pieces = inside.iter().map(|clip| &clip.2).fold(None::<&Vec<f64>>, |best, one| if best.is_none_or(|best| sum(one) > sum(best)) { Some(one) } else { best }).cloned().unwrap_or_default();
            let long = rounded(sum(&pieces), 2);
            // cameras that film longer than there is something to see belong to other clips
            let shots = if staging.shots.last().is_some_and(|last| last.1 > long + 0.05) { Vec::new() } else { shots_of(&staging.shots, &cameras) };
            whole += long;
            everybody.extend(who.values().cloned());
            let at = staging.origin.as_ref().and_then(|origin| origin.get(12..15)).map(|at| at.iter().map(|value| rounded(*value, 2)).collect::<Vec<_>>());
            json!({"p": part, "path": path, "long": long, "at": at, "cast": who.into_iter().collect::<Vec<_>>(), "props": things.into_iter().collect::<Vec<_>>(), "gone": gone,
                   "hidden": hidden, "stands": stands, "shots": shots})
        }).collect();
        let mut everybody: Vec<String> = everybody.into_iter().collect();
        everybody.sort();
        (scene.clone(), json!({"n": scene, "sections": rows, "long": rounded(whole, 1), "cast": everybody}))
    }).collect();
    result.sort_by_cached_key(|(scene, _)| natural(scene));
    result.into_iter().map(|(_, scene)| scene).collect()
}

impl Manager {
    fn everyone(&self) -> Result<Arc<Vec<Person>>> {
        let game = self.game_folder()?;
        let mut kept = self.stage.people.lock();
        if let Some((_, people)) = kept.as_ref().filter(|(of, _)| *of == game) {
            return Ok(people.clone());
        }
        let people: Arc<Vec<Person>> = Arc::new(serde_json::from_slice(&self.ask_engine("people", json!({}))?)?);
        *kept = Some((game, people.clone()));
        Ok(people)
    }

    /// Every character, those of the story first. The first time, the engine reads who wears what.
    pub fn people(&self) -> Result<Vec<PersonRow>> {
        let mut rows: Vec<PersonRow> = self.everyone()?.iter().map(person_row).collect();
        rows.sort_by_cached_key(|row| (["story", "women", "men", "animals"].iter().position(|group| *group == row.g), row.n.starts_with("0x"), natural(&row.n)));
        Ok(rows)
    }

    /// Garments that anybody of their cut can wear, not made for one character: path, name, slot, cut.
    pub fn garments(&self) -> Result<Vec<(String, String, &'static str, &'static str)>> {
        let mut rows = Vec::new();
        for (folder, name) in self.names_like(r"%metapeds\_%", r"%\_full.%dd")? {
            let Some(found) = garment(&name) else { continue };
            let slot = slot_of(&found[1]);
            if !slot.is_empty() { rows.push((format!("{folder}/{name}"), name.split('.').next().unwrap_or("").to_string(), slot, if &found[3] == "m" { "men" } else { "women" })); }
        }
        rows.sort_by_cached_key(|row| natural(&row.1));
        Ok(rows)
    }

    /// How many ways a garment can be shown: its own pictures, and each colourway of the characters' kits.
    pub fn garment_colours(&self, path: &str) -> Result<Value> {
        self.ask_json("colours", json!({"name": garment_name(path)?}))
    }

    /// A garment on the game's own body of its cut, with plain clothes for the rest. Colour 0 is how its own pictures show it, 1 and on
    /// the colourways the characters wear it in.
    pub fn dressed(&self, path: &str, colour: u64) -> Result<Vec<u8>> {
        self.ask_engine("garment", json!({"name": garment_name(path)?, "colour": colour}))
    }

    /// The files of the game's models by their names.
    fn models_by_name(&self) -> Result<Arc<HashMap<String, String>>> {
        let stamp = (self.game_folder()?, self.index_summary()?.files);
        let mut kept = self.stage.things.lock();
        if let Some((_, models)) = kept.as_ref().filter(|(of, _)| *of == stamp) {
            return Ok(models.clone());
        }
        let mut rows = self.names_like("%", "%.zdr")?;
        rows.extend(self.names_like("%", "%.zft")?);
        let models: Arc<HashMap<String, String>> = Arc::new(rows.into_iter().map(|(folder, name)| (name.rsplit_once('.').map_or("", |(stem, _)| stem).to_lowercase(), format!("{folder}/{name}"))).collect());
        *kept = Some((stamp, models.clone()));
        Ok(models)
    }

    /// The clips of a clip dictionary (name, seconds, what it moves, the model of a thing or of the vehicle that it steers), and the
    /// animals it is for.
    pub fn clips(&self, path: &str) -> Result<Value> {
        #[derive(serde::Deserialize)]
        struct Moves { clips: Vec<(String, f64, String, Value)>, animals: Vec<String> }
        let said: Moves = serde_json::from_slice(&self.ask_engine("moves", json!({"path": path}))?)?;
        let models = if said.clips.iter().any(|clip| ["thing", "surface"].contains(&clip.2.as_str())) { self.models_by_name()? } else { Default::default() };
        let lost = |value: &Value| !(value.is_null() || value == &json!(false) || value == &json!(0));
        let mut rows: Vec<(String, f64, String, String)> = said.clips.into_iter().map(|(name, long, moves, missing)| {
            let small = name.to_lowercase();
            let moves = if long > 0.0 && !lost(&missing) { moves } else { "gone".into() };
            let model = if ["thing", "surface"].contains(&moves.as_str()) { model_of(&small, &models) } else { String::new() };
            (name, long, moves, model)
        }).collect();
        drives(&mut rows);
        rows.sort_by_cached_key(|clip| natural(&clip.0));
        let people = if said.animals.is_empty() { Default::default() } else { self.everyone()? };
        let animals: Vec<(String, u64)> = said.animals.into_iter().filter_map(|one| people.iter().find(|person| person.0 == one).map(|person| (one, person.2))).collect();
        Ok(json!({"clips": rows, "animals": animals}))
    }

    /// The scenes of the story, with who plays in them, with what, and when the camera changes. Read once, then kept.
    pub fn scenes(&self) -> Result<Value> {
        let whole = |rows: Vec<(String, String)>| rows.into_iter().map(|(folder, name)| format!("{folder}/{name}")).collect::<Vec<String>>();
        let paths = whole(self.names_like(&format!("%{SCENES}%"), "cin@%.%cd")?);
        let (game, mut packs) = (self.game_folder()?, paths.iter().map(|path| format!("{}.rpf", path.split(".rpf").next().unwrap_or(""))).collect::<Vec<_>>());
        packs.sort();
        packs.dedup();
        let dates: Vec<Value> = packs.iter().filter_map(|pack| { let about = disk::about(game.join(pack)).ok()?; Some(json!([pack, about.len(), disk::changed(&about) / 1_000_000_000])) }).collect();
        let (stamp, file) = (json!([FORMAT, paths.len(), dates]), self.paths.root.join("scenes.json"));
        let kept: Value = read_json(&file).unwrap_or_default();
        if kept["stamp"].as_str().and_then(|kept| serde_json::from_str::<Value>(kept).ok()).as_ref() == Some(&stamp) {
            return Ok(kept["scenes"].clone());
        }
        fn asked<T: serde::de::DeserializeOwned>(manager: &Manager, what: &str, files: &[String], pieces: bool) -> Result<Vec<T>> {
            let mut all = Vec::with_capacity(files.len());
            for some in files.chunks(200) {
                let question = if pieces { json!({"paths": some, "pieces": true}) } else { json!({"paths": some}) };
                all.extend(serde_json::from_slice::<Vec<T>>(&manager.ask_engine(what, question)?)?);
            }
            Ok(all)
        }
        let files = whole(self.names_like(&format!("%{STAGINGS}%"), "%.%as")?);
        let said: Vec<Option<Staging>> = asked(self, "stagings", &files, false)?;
        let stem = |file: &String| file.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |(stem, _)| stem).to_lowercase();
        let stagings = files.iter().zip(said).filter_map(|(file, staging)| Some((stem(file), staging?))).collect();
        let clips: Vec<Vec<Clip>> = asked::<Option<Vec<Clip>>>(self, "clips", &paths, true)?.into_iter().map(Option::unwrap_or_default).collect();
        let scenes = Value::Array(scenes_of(&paths, &clips, &stagings, &Cast::new(&self.everyone()?), &*self.models_by_name()?));
        write_json(&file, &json!({"stamp": stamp.to_string(), "scenes": scenes}))?;
        Ok(scenes)
    }
}

fn garment(name: &str) -> Option<regex::Captures<'_>> {
    pattern!(r"^([a-z]+)_(([mf])([rbox])1)_(\d+)_(.+)_full\.[a-z]dd$").captures(name)
}

pub(crate) fn garment_name(path: &str) -> Result<&str> {
    match path.rsplit_once('/') {
        Some((folder, name)) if folder.contains("metapeds_") && garment(name).is_some() => Ok(name.rsplit_once('.').map_or(name, |(stem, _)| stem)),
        _ => bail!("This is not a garment."),
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::stage::*;

    #[test]
    fn a_clip_finds_the_model_that_it_moves() {
        let models: HashMap<String, String> = ["polmav", "water_decal", "water_decal_01"].iter().map(|name| (name.to_string(), format!("{name}.zdr"))).collect();
        let found = |clip: &str| model_of(clip, &models);
        // a model of just that name is meant, and not the one that it would be without its number
        assert_eq!((found("polmav^0_0"), found("water_decal_01"), found("water_decal_02"), found("vehicle_0")), ("polmav.zdr".into(), "water_decal_01.zdr".into(), "water_decal.zdr".into(), String::new()));
        let row = |name: &str, moves: &str, model: &str| (name.to_string(), 1.0, moves.to_string(), model.to_string());
        let mut rows = [row("polmav^0_0", "thing", "polmav.zdr"), row("polmav^0_0_input", "input", ""), row("vehicle_0", "thing", ""), row("vehicle_0_input", "input", ""), row("pad", "input", "")];
        drives(&mut rows);
        assert_eq!(rows.each_ref().map(|row| row.3.as_str()), ["polmav.zdr", "polmav.zdr", "", "", ""]);
    }

    #[test]
    fn numbers_are_the_game_s() {
        assert_eq!([number("adder"), number("Adder"), number("")], [0xB779_A091, 0xB779_A091, 0]);
    }

    #[test]
    fn people_have_names_and_groups() {
        let person = |name: &str, head: Option<&str>, frame: &str| person_row(&(name.into(), 3, 1, head.map(str::to_string), Some(frame.into())));
        assert_eq!((person("player_story000_00", None, "").n.as_str(), person("cs_nate_bozer", None, "").n.as_str()), ("Lucia", "Nate Bozer"));
        assert_eq!(person("00112233445566aa", Some("ann_lee"), "mp_female"), PersonRow { id: "00112233445566aa".into(), n: "Ann Lee".into(), g: "women", looks: 3, full: 1 });
    }

    #[test]
    fn a_scene_shows_what_its_file_says() {
        let said = |clip: &str, model: &str| (u64::from(number(clip)), model.to_string());
        let staging = Staging {
            people: vec![said("lucia", "player_story000_00")],
            things: vec![said("ib_cellphone", "prop_phone_01a"), said("prop_bag", "a_model_that_is_not_there")],
            shots: vec![(0.0, 1.0, number("rs_camera_2").into(), 0.0), (1.0, 3.0, number("rs_camera_1").into(), 0.5), (3.0, 4.0, number("jump_hood").into(), 0.0)],
            hidden: vec![(number("ib_cellphone").into(), 0.0, 1.25)],
            stands: vec![(number("lucia").into(), 1.5, [3.0, 4.0, 0.25]), (number("ib_cellphone").into(), 0.0, [1.0, 0.0, 0.0])],
            origin: None,
        };
        let names = ["lucia", "lucia_face", "ib_cellphone", "prop_bag", "prop_camera_01a", "nobody", "rs_camera_1", "rs_camera_2", "jump_hood", "Lucia^1_s_gameflow_taxi", "jason^1_s_gameflow_taxi"];
        let clips: Vec<Clip> = names.iter().map(|name| (name.to_string(), Value::Null, vec![1.0, 3.0])).collect();
        let models = ["prop_phone_01a", "prop_bag", "prop_camera_01a"].map(|name| (name.to_string(), format!("x/{name}.zdr"))).into();
        let people: Vec<Person> = vec![("player_story000_00".into(), 1, 0, None, None)];
        let scenes = scenes_of(&["a.rpf/cin@test_p1_t01.zcd".into()], &[clips], &HashMap::from([("test_p1_t01".to_string(), staging)]), &Cast::new(&people), &models);
        let section = &scenes[0]["sections"][0];
        assert_eq!((&scenes[0]["n"], &section["p"], &section["long"]), (&json!("test"), &json!("p1_t01"), &json!(4.0)));
        assert_eq!(section["cast"], json!([["lucia", "player_story000_00"]]));
        // a camera in somebody's hand is a thing, and what the file does not know goes by its name
        assert_eq!(section["props"], json!([["ib_cellphone", "x/prop_phone_01a.zdr"], ["prop_bag", "x/prop_bag.zdr"], ["prop_camera_01a", "x/prop_camera_01a.zdr"]]));
        assert_eq!((&section["gone"], &section["hidden"]), (&json!(["jason^1_s_gameflow_taxi", "nobody"]), &json!({"ib_cellphone": [[0.0, 1.25]]})));
        // only people have a size of their own
        assert_eq!(section["stands"], json!({"lucia": [1.5, 3.0, 4.0, 0.25]}));
        assert_eq!(section["shots"], json!([[0.0, 1.0, "rs_camera_2", 0.0], [1.0, 3.0, "rs_camera_1", 0.5], [3.0, 4.0, "jump_hood", 0.0]]));
    }

    #[test]
    fn nobody_stands_in_for_anybody() {
        let people: Vec<Person> = ["cs_brian_heder", "cs_ann", "player_story000_00"].iter().map(|name| (name.to_string(), 1, 0, None, None)).collect();
        let cast = Cast::new(&people);
        let found = cast.of(&["brian", "Lucia", "cs_ann^1", "someone"], &[(5, "cs_brian_heder".into())]);
        assert_eq!(found.into_iter().collect::<Vec<_>>(), [("Lucia".into(), "player_story000_00".into()), ("brian".into(), "cs_brian_heder".into()), ("cs_ann^1".into(), "cs_ann".into())]);
    }
}
