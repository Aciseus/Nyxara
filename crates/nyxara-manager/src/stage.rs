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

const FORMAT: u64 = 2;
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

/// The number of a clip, and the character it moves.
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

/// How long a camera of a stretch films: from, to, and its number.
type Cut = (f64, f64, u64);

/// When which camera films. A clip plays a scene's stretches one after the other, in pieces that end where the camera changes. The
/// scene's file says how long each camera of a stretch films, but not which stretch comes first: the order is the one in which all their
/// changes meet the ends of pieces.
struct Order<'a> {
    ends: Vec<f64>,
    stretches: &'a [Vec<Cut>],
    best: Vec<Cut>,
    tries: usize,
}

impl Order<'_> {
    fn follow(&mut self, time: f64, left: &[usize], chosen: &[Cut]) {
        let long = |cuts: &[Cut]| cuts.iter().map(|(from, to, _)| to - from).sum::<f64>();
        self.tries += 1;
        if long(chosen) > long(&self.best) { self.best = chosen.to_vec(); }
        if time > self.ends.last().copied().unwrap_or(0.0) - 0.03 || self.tries > 4000 {
            return;
        }
        for &one in left {
            let stretch = &self.stretches[one];
            if stretch.iter().all(|(_, end, _)| self.ends.iter().any(|known| (time + end - known).abs() < 0.03)) {
                let rest: Vec<usize> = left.iter().copied().filter(|&other| other != one).collect();
                let more: Vec<Cut> = chosen.iter().copied().chain(stretch.iter().map(|(from, to, camera)| (time + from, time + to, *camera))).collect();
                let until = stretch.iter().map(|cut| cut.1).fold(0.0, f64::max);
                self.follow(time + until, &rest, &more);
            }
        }
    }
}

fn rounded(number: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (number * scale).round() / scale
}

fn shots_of(pieces: &[f64], stretches: &[Vec<Cut>], cameras: &HashMap<u64, &str>) -> Vec<(f64, f64, String)> {
    let ends = std::iter::once(0.0).chain(pieces.iter().scan(0.0, |at, piece| { *at += piece; Some(*at) })).collect();
    let left: Vec<usize> = (0..stretches.len()).filter(|&one| stretches[one].first().is_some_and(|cut| cut.0 < 0.03)).collect();
    let mut order = Order { ends, stretches, best: Vec::new(), tries: 0 };
    order.follow(0.0, &left, &[]);
    order.best.iter().filter_map(|(from, to, camera)| Some((rounded(*from, 3), rounded(*to, 3), cameras.get(camera)?.to_string()))).collect()
}

/// What the file of a scene says about one section.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
struct Staging {
    people: Vec<Said>,
    cuts: Vec<Vec<Cut>>,
    origin: Option<Vec<f64>>,
}

/// A clip: its name, something the window does not need, and how long each piece of it is.
type Clip = (String, Value, Vec<f64>);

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
            let cameras: HashMap<u64, &str> = names.iter().filter(|name| name.contains("camera")).map(|name| (number(name).into(), *name)).collect();
            let bodies: Vec<&str> = names.iter().copied().filter(|name| !name.contains("camera") && !name.ends_with("_face")).collect();
            let who = cast.of(&bodies, &staging.people);
            let things: BTreeMap<&str, &String> = bodies.iter().filter(|name| !who.contains_key(**name)).filter_map(|name| Some((*name, models.get(&name.split('^').next()?.to_lowercase())?))).collect();
            let mut gone: Vec<&str> = bodies.iter().copied().filter(|name| !who.contains_key(*name) && !things.contains_key(name)).collect();
            gone.sort();
            let sum = |pieces: &Vec<f64>| pieces.iter().sum::<f64>();
            let pieces = inside.iter().map(|clip| &clip.2).fold(None::<&Vec<f64>>, |best, one| if best.is_none_or(|best| sum(one) > sum(best)) { Some(one) } else { best }).cloned().unwrap_or_default();
            let long = rounded(sum(&pieces), 2);
            whole += long;
            everybody.extend(who.values().cloned());
            let at = staging.origin.as_ref().and_then(|origin| origin.get(12..15)).map(|at| at.iter().map(|value| rounded(*value, 2)).collect::<Vec<_>>());
            json!({"p": part, "path": path, "long": long, "at": at, "cast": who.into_iter().collect::<Vec<_>>(), "props": things.into_iter().collect::<Vec<_>>(), "gone": gone,
                   "shots": shots_of(&pieces, &staging.cuts, &cameras)})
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

    /// The clips of a clip dictionary (name, seconds, what it moves, the model of a thing), and the animals it is for.
    pub fn clips(&self, path: &str) -> Result<Value> {
        #[derive(serde::Deserialize)]
        struct Moves { clips: Vec<(String, f64, String, Value)>, animals: Vec<String> }
        let said: Moves = serde_json::from_slice(&self.ask_engine("moves", json!({"path": path}))?)?;
        let models = if said.clips.iter().any(|clip| clip.2 == "thing") { self.models_by_name()? } else { Default::default() };
        let lost = |value: &Value| !(value.is_null() || value == &json!(false) || value == &json!(0));
        let mut rows: Vec<(String, f64, String, String)> = said.clips.into_iter().map(|(name, long, moves, missing)| {
            let small = name.to_lowercase();
            let bare = pattern!(r"(\^\d+)?(_\d+)?$").replace(&small, "").into_owned();
            let model = if moves == "thing" { models.get(&bare).or_else(|| models.get(&small)).cloned().unwrap_or_default() } else { String::new() };
            (name, long, if long > 0.0 && !lost(&missing) { moves } else { "gone".into() }, model)
        }).collect();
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
    fn stretches_are_put_in_the_order_that_fits() {
        // the second stretch has to come first: only then do all changes meet the ends of pieces
        let stretches = [vec![(0.0, 3.0, 1)], vec![(0.0, 1.0, 2), (1.0, 2.0, 1)]];
        let shots = shots_of(&[1.0, 1.0, 3.0], &stretches, &HashMap::from([(1, "camera_a"), (2, "camera_b")]));
        assert_eq!(shots, [(0.0, 1.0, "camera_b".into()), (1.0, 2.0, "camera_a".into()), (2.0, 5.0, "camera_a".into())]);
    }

    #[test]
    fn nobody_stands_in_for_anybody() {
        let people: Vec<Person> = ["cs_brian_heder", "cs_ann", "player_story000_00"].iter().map(|name| (name.to_string(), 1, 0, None, None)).collect();
        let cast = Cast::new(&people);
        let found = cast.of(&["brian", "Lucia", "cs_ann^1", "someone"], &[(5, "cs_brian_heder".into())]);
        assert_eq!(found.into_iter().collect::<Vec<_>>(), [("Lucia".into(), "player_story000_00".into()), ("brian".into(), "cs_brian_heder".into()), ("cs_ann^1".into(), "cs_ann".into())]);
    }
}
