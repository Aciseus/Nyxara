//! `collect`: everything of one sort at once, out of an archive or the whole game.
//!
//! Some sorts become a file for each one they find, with `index.jsonl` beside them, which has a line for each: films, game data as
//! JSON, tables as XML, walking maps as glTF. For others all files together make one: the height of the land, how vehicles drive,
//! what vehicles, weapons and clothes there are. What the world has besides its models, and the lists of the game, become a file for
//! each sort of thing. Without a folder to write to it only says what there is.
//!
//! A file that cannot be read is reported and does not stop the others.

use nyxara_core::context::{claim, safe, Ctx};
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash::joaat;
use nyxara_core::kind;
use nyxara_core::rpf::{Archive, Entry};
use nyxara_formats::catalogue::{clothes, handling, vehicles, weapons};
use nyxara_formats::heightmap::{self, HeightMap, Side};
use nyxara_formats::survey::{self, Sort, Survey};
use nyxara_formats::{audio::meta, awc, breaking, cloth, dialogue::Talk, font, looks, model, navmesh, pso, rbf, shapes, sizes, subtitles, texttable, weather};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum What {
    /// Films as they are, in folders by their sort
    Films,
    /// Game data as JSON, with the names of its fields
    Data,
    /// Tables of the older form as XML
    Tables,
    /// A list of all textures: size, format, levels, where each is and which are the same
    Textures,
    /// The height of the land as pictures: one with 16 bits, one of grey and one with colours
    Heights,
    /// Where people walk and cars drive, as glTF
    Paths,
    /// How each vehicle drives
    Handling,
    /// Vehicles with their colours, parts and lights
    Vehicles,
    /// Weapons with the parts that can be on them, and their presets
    Weapons,
    /// Clothes and outfits of each character
    Wardrobe,
    /// What the world has besides models: roads, car parks, lifts, water, cover, zones, missions and more, as JSON and glTF
    World,
    /// Tattoos, shops and prices, number plates, liveries, the order of the story, events of cutscenes
    Lists,
    /// Which sound plays which wave, who says what, and the songs of the radio, as JSON
    Sounds,
    /// Who says which line, with its text and its sound, as JSON
    Dialogue,
    /// The fonts of the menus as TrueType
    Fonts,
    /// The subtitles of the films as SRT, with what they say
    Subtitles,
    /// Which models use each texture, and for what
    Users,
    /// The weathers with their light at each hour, and what changes them, as JSON
    Weather,
    /// Every model of the map: its size, how far away it is drawn, at which hours it is there, its file
    Models,
    /// How things break: what they consist of, how much each part weighs and takes, as JSON
    Breaking,
    /// Cloth that moves by itself: its points and springs as JSON, its shape as glTF
    Cloth,
}

#[derive(clap::Args)]
pub struct Options {
    #[arg(value_enum)]
    pub what: What,
    /// The folder of the game, or an archive
    pub place: PathBuf,
    /// The folder to write to. Without it nothing is written, only listed
    #[arg(short = 'o', long = "out", value_name = "FOLDER")]
    pub to: Option<PathBuf>,
}

/// Files with more bytes than this are no game data.
const LARGEST: u64 = 256 << 20;
/// How much of a film is copied at once.
const PIECE: u64 = 16 << 20;

struct Job<'a> {
    ctx: &'a Ctx,
    archives: Vec<Archive>,
    words: HashMap<u32, String>,
    to: Option<&'a Path>,
    failed: AtomicUsize,
}

type File<'a> = (&'a Archive, &'a Entry);

/// Writes a file under another name first, so that one with its own name is always whole.
fn write(file: &Path, fill: impl FnOnce(&mut std::fs::File) -> Result<()>) -> Result<()> {
    if let Some(folder) = file.parent() { std::fs::create_dir_all(folder)?; }
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let written = std::fs::File::create(&part).map_err(Into::into).and_then(|mut open| fill(&mut open)).and_then(|()| Ok(std::fs::rename(&part, file)?));
    if written.is_err() { let _ = std::fs::remove_file(&part); }
    written.with_context(|| format!("writing {}", file.display()))
}

impl Job<'_> {
    fn path(&self, (archive, entry): File) -> String {
        format!("{}/{}", archive.label, self.ctx.name(entry))
    }

    fn word(&self, hash: u32) -> Option<String> {
        self.words.get(&hash).cloned()
    }

    fn model(&self, hash: u64) -> Option<String> {
        self.ctx.names.get(hash).map(str::to_string)
    }

    /// The files of these sorts, and if wanted those of which nobody knows the sort.
    fn files(&self, sorts: &[&str], unknown: bool) -> Vec<File<'_>> {
        let all = self.archives.iter().flat_map(|archive| archive.entries.iter().filter(|entry| !archive.is_archive(entry)).map(move |entry| (archive, entry)));
        all.filter(|(_, entry)| kind::of(self.ctx.ending(entry), &self.ctx.name(entry)).map_or(unknown, |sort| sorts.contains(&sort))).collect()
    }

    /// The files that can have game data in them: such files are of many types, and some have none.
    fn data(&self) -> Vec<File<'_>> {
        let mut files = self.files(&["data", "map"], true);
        files.retain(|file| file.1.size <= LARGEST);
        files
    }

    /// Files of one of these sorts or of none, that are neither large nor in blocks, as those of the game's memory are.
    fn simple(&self, sorts: &[&str]) -> Vec<File<'_>> {
        let mut files = self.files(sorts, true);
        files.retain(|file| file.1.size <= LARGEST && file.1.first == 0);
        files
    }

    /// Does something with the contents of each file, many at a time, and tells how far it is. What it cannot read is reported.
    fn each<T: Send>(&self, files: &[File], work: impl Fn(File, &[u8], usize) -> Result<Option<T>> + Sync) -> Vec<T> {
        let done = AtomicUsize::new(0);
        files.par_iter().filter_map(|&(archive, entry)| {
            let made = archive.read(&self.ctx.exe, entry).and_then(|contents| work((archive, entry), &contents, entry.first as usize));
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 100 == 0 || done == files.len() { eprintln!("progress {done} {}", files.len()); }
            self.reported((archive, entry), made)
        }).collect()
    }

    fn reported<T>(&self, file: File, made: Result<Option<T>>) -> Option<T> {
        made.unwrap_or_else(|error| {
            eprintln!("{}: {error:#}", self.path(file));
            self.failed.fetch_add(1, Ordering::Relaxed);
            None
        })
    }

    /// Writes a file with this name if there is a folder for it. Says how the file is called there.
    fn save(&self, name: &str, bytes: &[u8]) -> Result<String> {
        let name = safe(name);
        if let Some(folder) = self.to {
            let file = folder.join(&name);
            claim(&file, &name)?;
            write(&file, |file| Ok(file.write_all(bytes)?))?;
        }
        Ok(name)
    }

    fn save_json(&self, name: &str, value: &Value) -> Result<String> {
        self.save(name, &serde_json::to_vec_pretty(value)?)
    }

    /// Prints a line for each thing that was found, and writes them all beside the files.
    fn tell(&self, rows: Vec<Value>) -> Result<()> {
        if let Some(folder) = self.to.filter(|_| !rows.is_empty()) {
            let lines: String = rows.iter().map(|row| format!("{row}\n")).collect();
            write(&folder.join("index.jsonl"), |file| Ok(file.write_all(lines.as_bytes())?))?;
        }
        let mut out = std::io::BufWriter::new(std::io::stdout());
        for row in &rows {
            if self.ctx.json { writeln!(out, "{row}")? } else { writeln!(out, "{}", row["path"].as_str().or(row["file"].as_str()).or(row["hash"].as_str()).unwrap_or("?"))? }
        }
        out.flush()?;
        let (failed, place) = (self.failed.load(Ordering::Relaxed), self.to.map_or("nothing was written".to_string(), |folder| format!("they are in {}", folder.display())));
        eprintln!("Found: {}; {place}. Not readable: {failed}.", rows.len());
        ensure!(!rows.is_empty() || failed == 0, "none of the {failed} files could be read");
        Ok(())
    }

    /// The films. They lie in archives as they are, so they are copied piece by piece: some have gigabytes.
    fn films(&self) -> Result<Vec<Value>> {
        let files = self.files(&["film"], false);
        let bytes: u64 = files.iter().map(|file| file.1.size).sum();
        let (mut copied, mut rows) = (0, Vec::new());
        for file @ (archive, entry) in files {
            let path = self.path(file);
            let row = nyxara_engine::serve::film(archive, entry).and_then(|film| {
                let name = self.ctx.name(entry);
                let inner = name.rsplit_once('/').map_or("", |parts| parts.0);
                // archives of films have a folder for each sort; without one the archive says it
                let sort = if inner.is_empty() { archive.label.rsplit('/').next().and_then(|label| label.rsplit_once('.')).map_or("other", |parts| parts.0) } else { inner };
                let saved = safe(&format!("{sort}/{}", name.rsplit('/').next().unwrap_or(&name)));
                if let Some(folder) = self.to {
                    let target = folder.join(&saved);
                    claim(&target, &path)?;
                    write(&target, |out| {
                        let mut at = 0;
                        while at < entry.size {
                            let length = PIECE.min(entry.size - at);
                            out.write_all(&archive.source.bytes(archive.start + entry.at + at, length as usize)?)?;
                            at += length;
                            eprintln!("progress {} {bytes}", copied + at);
                        }
                        Ok(())
                    })?;
                }
                let mut row = film.as_json();
                (row["path"], row["file"], row["category"], row["size"]) = (path.clone().into(), saved.into(), sort.into(), entry.size.into());
                Ok(Some(row))
            });
            rows.extend(self.reported(file, row));
            copied += entry.size;
        }
        Ok(rows)
    }

    fn game_data(&self) -> Result<Vec<Value>> {
        Ok(self.each(&self.data(), |file, contents, first| {
            // texts have the same form and are no data
            if texttable::is_table(contents) && texttable::entries(contents).is_ok_and(|texts| texts.is_some()) { return Ok(None); }
            if first == 0 && !contents.starts_with(b"PSIN") { return Ok(None); }
            let Some(data) = pso::to_json(contents, first, &|hash| self.word(hash))? else { return Ok(None) };
            let path = self.path(file);
            let saved = self.save_json(&format!("{path}.json"), &data)?;
            Ok(Some(json!({ "path": path, "file": saved, "type": data["root"]["$type"], "size": contents.len(), "blocks": data["blocks"].as_array().map(Vec::len) })))
        }))
    }

    fn tables(&self) -> Result<Vec<Value>> {
        Ok(self.each(&self.data(), |file, contents, _| {
            if !contents.starts_with(rbf::MAGIC) { return Ok(None); }
            let path = self.path(file);
            let saved = self.save(&format!("{path}.xml"), rbf::to_xml(contents)?.as_bytes())?;
            let mut row = rbf::counts(contents)?.as_json();
            (row["path"], row["file"], row["size"]) = (path.into(), saved.into(), contents.len().into());
            Ok(Some(row))
        }))
    }

    fn paths(&self) -> Result<Vec<Value>> {
        let ending = self.ctx.exe.platform.ext("nv");
        let mut files = self.files(&["navigation"], false);
        files.retain(|file| self.ctx.name(file.1).ends_with(&ending) || file.1.first > 0);
        Ok(self.each(&files, |file, contents, first| {
            let path = self.path(file);
            if !path.ends_with(&ending) { return Ok(None); }
            let mesh = navmesh::read(contents, first)?;
            let sorts: BTreeMap<String, usize> = mesh.sorts().into_iter().map(|(flags, count)| (format!("{flags:08x}"), count)).collect();
            let about = json!({ "area": mesh.area, "low": mesh.limits[0], "high": mesh.limits[1], "polygons": mesh.polygons.len(), "corners": mesh.positions.len(), "flags": sorts });
            if mesh.polygons.is_empty() { return Ok(None); }
            let name = path.rsplit('/').next().unwrap_or(&path);
            let saved = self.save(&format!("{path}.glb"), &shapes::glb(name, shapes::navmesh_sorts(name, mesh))?)?;
            let mut row = about;
            (row["path"], row["file"]) = (path.clone().into(), saved.into());
            Ok(Some(row))
        }))
    }

    fn heights(&self) -> Result<Vec<Value>> {
        let maps = self.each(&self.data(), |_, contents, _| if heightmap::is_one(contents) { HeightMap::read(contents).map(Some) } else { Ok(None) });
        if maps.is_empty() { return Ok(Vec::new()); }
        let mut rows = Vec::new();
        for (name, map) in heightmap::best(maps)? {
            let mut files = Vec::new();
            for (side, called) in [(Side::Highest, "highest"), (Side::Lowest, "lowest")] {
                if side == Side::Lowest && map.lowest.is_empty() { continue; }
                files.push(self.save(&format!("{name}_{called}_16bit.png"), &map.deep(side)?)?);
                files.push(self.save(&format!("{name}_{called}_grey.png"), &map.grey(side)?)?);
                files.push(self.save(&format!("{name}_{called}_map.png"), &map.land(side)?)?);
            }
            // what somebody needs to put the picture into a map editor
            rows.push(json!({
                "file": files[0], "files": files, "width": map.across, "height": map.up, "metres_per_pixel": map.cell(), "low": map.low, "high": map.high,
                "metres_per_step_of_16_bits": (map.high[2] - map.low[2]) / 65535.0, "known_cells": map.full(),
            }));
        }
        Ok(rows)
    }

    /// Fills a list with what many files say, one after the other.
    fn filled<T: Default + Send>(&self, files: &[File], look: impl Fn(&mut T, File, &[u8], usize) -> Result<()> + Sync) -> T {
        let all = Mutex::new(T::default());
        self.each(files, |file, contents, first| {
            // files of other forms have nothing to say here
            if pso::Layout::any(contents, first).is_err() { return Ok(None); }
            look(&mut all.lock().unwrap_or_else(|broken| broken.into_inner()), file, contents, first).map(|()| None::<()>)
        });
        all.into_inner().unwrap_or_else(|broken| broken.into_inner())
    }

    /// Saves one file with a list of things, and gives a row for each of these.
    fn list(&self, name: &str, value: &Value, items: &[Value]) -> Result<Vec<Value>> {
        if items.is_empty() { return Ok(Vec::new()); }
        let saved = self.save_json(name, value)?;
        Ok(items.iter().map(|item| json!({ "path": item["name"].as_str().or(item["model"].as_str()), "hash": item["hash"], "file": saved })).collect())
    }

    /// All things of these sorts, a file for each sort: its lines as JSON, and where they are as glTF.
    fn survey(&self, sorts: &'static [Sort]) -> Result<Vec<Value>> {
        let all = self.each(&self.data(), |file, contents, first| {
            let found = Survey::of(sorts, contents, first, &self.path(file), &|hash| self.word(hash), &|hash| self.model(hash))?;
            Ok((!found.is_empty()).then_some(found))
        });
        let mut whole = Survey::default();
        for found in all { whole.join(found); }
        whole.topics()?.into_iter().map(|topic| {
            let file = self.save(&format!("{}.json", topic.name), format!("[\n{}\n]\n", topic.lines.join(",\n")).as_bytes())?;
            let model = topic.model.map(|model| self.save(&format!("{}.glb", topic.name), &model)).transpose()?;
            Ok(json!({ "path": topic.name, "file": file, "model": model, "things": topic.lines.len() }))
        }).collect()
    }

    fn sounds(&self) -> Result<Vec<Value>> {
        let waves = |hash: u32| self.ctx.short.get(hash, nyxara_core::short::Kind::Sound).map(str::to_string);
        Ok(self.each(&self.simple(&["data"]), |file, contents, _| {
            if !meta::is_one(contents) { return Ok(None); }
            let about = meta::to_json(contents, &|hash| self.word(hash), &waves)?;
            let (path, count) = (self.path(file), ["voices", "stations", "objects"].iter().find_map(|list| about[list].as_array()).map(Vec::len));
            Ok(Some(json!({ "path": path, "file": self.save_json(&format!("{path}.json"), &about)?, "sort": about["sort"], "things": count })))
        }))
    }

    fn dialogue(&self) -> Result<Vec<Value>> {
        let mut found = self.each(&self.data(), |file, contents, first| {
            let path = self.path(file);
            let talk = Talk::of(contents, first, &path)?;
            Ok((!talk.is_empty()).then_some((path, talk)))
        });
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut talk = Talk::default();
        for (_, other) in found { talk.join(other); }
        if talk.is_empty() { return Ok(Vec::new()); }
        let wanted: HashSet<u32> = talk.lines().iter().map(|line| line.hash()).collect();
        let mut banks: HashMap<u32, Vec<String>> = HashMap::new();
        let mut sounds = self.each(&self.files(&["sound"], false), |file, contents, _| {
            let mut here: Vec<u32> = awc::hashes(contents)?.into_iter().map(|hash| hash & nyxara_core::short::SOUND_BITS).filter(|hash| wanted.contains(hash)).collect();
            here.sort_unstable();
            here.dedup();
            Ok((!here.is_empty()).then(|| (self.path(file), here)))
        });
        sounds.sort_unstable();
        for (path, hashes) in sounds { hashes.into_iter().for_each(|hash| banks.entry(hash).or_default().push(path.clone())); }
        let texts = self.texts();
        let lines = talk.as_json(&|hash| self.word(hash), |label| texts.get(&joaat(label)).cloned(), |hash| banks.get(&hash).cloned().unwrap_or_default());
        let rows: Vec<String> = lines.iter().map(Value::to_string).collect();
        let file = self.save("dialogue.json", format!("[\n{}\n]\n", rows.join(",\n")).as_bytes())?;
        Ok(lines.into_iter().map(|mut line| { line["path"] = line["label"].clone(); line["file"] = file.clone().into(); line }).collect())
    }

    fn fonts(&self) -> Result<Vec<Value>> {
        // the same font is in many movies: one with more letters wins
        let mut all: Vec<(String, font::Font, String)> = self.each(&self.simple(&["interface"]), |file, contents, _| {
            if !font::is_movie(contents) { return Ok(None); }
            Ok(Some(font::read(contents)?.into_iter().map(|font| (font.title(), font, self.path(file))).collect::<Vec<_>>()))
        }).into_iter().flatten().collect();
        all.sort_by(|a, b| (&a.0, b.1.count(), &a.2).cmp(&(&b.0, a.1.count(), &b.2)));
        all.dedup_by(|later, first| later.0 == first.0);
        all.into_iter().map(|(title, font, path)| {
            let saved = self.save(&format!("{}.ttf", title.replace('/', "_")), &font.ttf()?)?;
            Ok(json!({ "path": path, "file": saved, "name": font.name, "bold": font.bold, "italic": font.italic, "letters": font.count() }))
        }).collect()
    }

    fn subtitles(&self) -> Result<Vec<Value>> {
        let texts = self.texts();
        Ok(self.each(&self.data(), |file, contents, _| {
            if !contents.starts_with(rbf::MAGIC) { return Ok(None); }
            let Some((block, lines)) = subtitles::read(contents)?.filter(|film| !film.1.is_empty()) else { return Ok(None) };
            let (path, text) = (self.path(file), |label: &str| texts.get(&joaat(label)).cloned());
            let known = lines.iter().filter(|line| text(&line.label).is_some()).count();
            let name = path.rsplit('/').next().unwrap_or(&path);
            let saved = self.save(&format!("{}.srt", name.rsplit_once('.').map_or(name, |parts| parts.0)), subtitles::to_srt(&lines, text).as_bytes())?;
            Ok(Some(json!({ "path": path, "file": saved, "texts": block, "lines": lines.len(), "known": known })))
        }))
    }

    /// Every texture that a model uses, with the models and what it is there for: its colours, its normals and so on.
    fn users(&self) -> Result<Vec<Value>> {
        type Users = BTreeMap<u64, (std::collections::BTreeSet<u32>, Vec<usize>)>;
        let files = self.files(&["model"], false);
        let found = self.each(&files, |file, contents, first| {
            let ending = ["dr", "dd", "ft"].iter().any(|ending| self.ctx.name(file.1).ends_with(&self.ctx.exe.platform.ext(ending)));
            if !ending || first == 0 { return Ok(None); }
            Ok(Some((self.path(file), model::maps(contents, first)?)))
        });
        let mut paths: Vec<(String, Vec<(u64, Vec<u32>)>)> = found;
        paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut users = Users::new();
        for (number, (_, maps)) in paths.iter().enumerate() {
            for (texture, uses) in maps {
                let user = users.entry(*texture).or_default();
                user.0.extend(uses);
                user.1.push(number);
            }
        }
        let list: Vec<Value> = users.iter().map(|(hash, (uses, models))| json!({
            "hash": format!("{hash:016x}"), "name": self.model(*hash), "for": uses.iter().map(|what| pso::named(*what, &|hash| self.word(hash))).collect::<Vec<_>>(), "models": models.iter().map(|number| &paths[*number].0).collect::<Vec<_>>(),
        })).collect();
        self.list("texture users.json", &json!(list), &list)
    }

    /// Weather and light: a file for each weather, and one for all of each other sort.
    fn weather(&self) -> Result<Vec<Value>> {
        let mut texts = self.each(&self.simple(&["data"]), |file, contents, _| {
            if !weather::is_one(contents) { return Ok(None); }
            Ok(Some((self.path(file), weather::read(contents)?)))
        });
        texts.sort_by(|a, b| a.0.cmp(&b.0));
        // the hours lie together in one text, but there can be several of these
        let of = |found: &[(weather::Sort, Value)], sort| -> Vec<Value> { found.iter().filter(|one| one.0 == sort).map(|one| one.1.clone()).collect() };
        let hours: Vec<Vec<Value>> = texts.iter().map(|text| of(&text.1, weather::Sort::Hours)).filter(|hours| !hours.is_empty()).collect();
        let mut names: HashMap<String, usize> = HashMap::new();
        let mut others: BTreeMap<weather::Sort, Vec<Value>> = BTreeMap::new();
        let mut rows = Vec::new();
        for (path, found) in texts {
            for (sort, mut one) in found {
                if sort != weather::Sort::Weathers {
                    if one.is_object() { one["from"] = path.clone().into(); }
                    others.entry(sort).or_default().push(one);
                    continue;
                }
                for hours in &hours { if one["hours"].is_null() { weather::at_hours(&mut one, hours); } }
                one["from"] = path.clone().into();
                let stem = path.rsplit('/').next().unwrap_or(&path);
                let mut name = one["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(stem.rsplit_once('.').map_or(stem, |parts| parts.0)).replace(['/', '\\'], "_");
                let count = names.entry(name.to_lowercase()).or_default();
                *count += 1;
                if *count > 1 { name = format!("{name} ({count})"); }
                rows.push(json!({ "path": name, "file": self.save_json(&format!("{}/{name}.json", sort.file()), &one)?, "from": path }));
            }
        }
        for (sort, list) in others { rows.push(json!({ "path": sort.file(), "file": self.save_json(&format!("{}.json", sort.file()), &json!(list))?, "things": list.len() })); }
        Ok(rows)
    }

    fn models(&self) -> Result<Vec<Value>> {
        let ending = self.ctx.exe.platform.ext("typ");
        let mut types = self.files(&["map"], false);
        types.retain(|file| self.ctx.name(file.1).ends_with(&ending));
        let mut all = self.each(&types, |file, contents, first| Ok(Some((self.path(file), sizes::read(contents, first)?))));
        all.sort_by(|a, b| a.0.cmp(&b.0));
        // the file of a shape, by the hash of its path and by its name
        let (mut paths, mut names) = (HashMap::new(), HashMap::new());
        for file in self.files(&["model"], false) {
            let path = self.path(file);
            let stem = path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map(|parts| joaat(parts.0));
            for name in [file.1.short.filter(|name| *name != 0), stem].into_iter().flatten() { names.entry(name).or_insert_with(|| path.clone()); }
            paths.entry(file.1.name).or_insert(path);
        }
        // most models are called like their file
        let asked: HashSet<u32> = all.iter().flat_map(|types| &types.1).flat_map(|size| [size.name, size.shape]).collect();
        let called: HashMap<u32, &str> = self.ctx.names.all().filter_map(|name| {
            let name = name.rsplit('/').next().unwrap_or(name);
            let name = name.split_once('.').map_or(name, |parts| parts.0);
            Some((joaat(name), name)).filter(|one| asked.contains(&one.0))
        }).collect();
        let word = |hash: u32| called.get(&hash).map(|name| name.to_string()).or_else(|| self.word(hash));
        // packs of the game say the same again
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for (types, sizes) in &all {
            for size in sizes {
                let file = paths.get(&size.path).or_else(|| names.get(&size.shape)).or_else(|| names.get(&size.name)).map(String::as_str);
                let mut row = size.json(&word, file, "");
                if !seen.insert(row.to_string()) { continue; }
                row["from"] = types.clone().into();
                rows.push(row);
            }
        }
        if rows.is_empty() { return Ok(rows); }
        rows.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
        let saved = self.save("models.json", format!("[\n{}\n]\n", lines.join(",\n")).as_bytes())?;
        Ok(rows.into_iter().map(|row| json!({ "path": row["name"], "hash": row["hash"], "file": saved })).collect())
    }

    fn breaking(&self) -> Result<Vec<Value>> {
        let ending = self.ctx.exe.platform.ext("ft");
        let mut files = self.files(&["model"], false);
        files.retain(|file| file.1.first > 0 && self.ctx.name(file.1).ends_with(&ending));
        Ok(self.each(&files, |file, contents, first| {
            let Some(about) = breaking::read(contents, first, &|hash| self.word(hash))? else { return Ok(None) };
            let path = self.path(file);
            Ok(Some(json!({ "path": path, "file": self.save_json(&format!("{path}.json"), &about)?, "mass": about["mass"], "groups": about["groups"].as_array().map(Vec::len) })))
        }))
    }

    /// Cloth has no type of its own that is known, so it is found by how it begins.
    fn cloth(&self) -> Result<Vec<Value>> {
        let mut files = self.files(&[], true);
        files.retain(|file| file.1.first > 0 && file.1.size <= LARGEST);
        Ok(self.each(&files, |file, contents, first| {
            if !cloth::is_one(contents) { return Ok(None); }
            // other files can begin like that
            let Ok(cloth) = cloth::read(contents, first) else { return Ok(None) };
            let path = self.path(file);
            let name = path.rsplit('/').next().unwrap_or(&path);
            let saved = self.save_json(&format!("{path}.json"), &cloth.json(&|hash| self.word(hash)))?;
            let model = cloth.part(name).map(|part| self.save(&format!("{path}.glb"), &shapes::glb(name, vec![part])?)).transpose()?;
            Ok(Some(json!({ "path": path, "file": saved, "model": model, "points": cloth.levels[0].points.len(), "worn": cloth.is_worn })))
        }))
    }

    fn all_handling(&self) -> handling::All {
        self.filled(&self.data(), |all: &mut handling::All, _, contents, first| all.look(contents, first, &|hash| self.word(hash)))
    }

    fn handling(&self) -> Result<Vec<Value>> {
        let all = self.all_handling().json(&|hash| self.word(hash));
        self.list("handling.json", &json!(all), &all)
    }

    /// The game's texts by their labels: English ones if there are any.
    fn texts(&self) -> HashMap<u32, String> {
        let mut tables = self.each(&self.files(&["text"], false), |file, contents, _| {
            if !texttable::is_table(contents) { return Ok(None); }
            Ok(texttable::entries(contents)?.map(|texts| (self.path(file), texts)))
        });
        let is_english = |path: &str| ["american", "english", "en_us", "en-us"].iter().any(|word| path.to_ascii_lowercase().contains(word));
        tables.sort_by(|a, b| (!is_english(&a.0), &a.0).cmp(&(!is_english(&b.0), &b.0)));
        let mut all = HashMap::new();
        for (label, text) in tables.into_iter().flat_map(|table| table.1) { all.entry(label).or_insert(text); }
        all
    }

    /// The vehicle whose file this is, 0 for what all share. None if it is no file about vehicles.
    fn vehicle(&self, entry: &Entry) -> Option<u32> {
        let name = self.ctx.name(entry);
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", &name));
        if file.starts_with("common_vehicle") { return Some(0); }
        file.starts_with("vehicleinfo").then(|| joaat(folder.rsplit('/').next().unwrap_or_default())).filter(|vehicle| *vehicle != 0)
    }

    fn vehicles(&self) -> Result<Vec<Value>> {
        let files = self.data();
        let about: Vec<File> = files.iter().filter(|file| self.vehicle(file.1).is_some()).copied().collect();
        let all = self.filled(&about, |all: &mut vehicles::Vehicles, file, contents, first| {
            all.look(contents, first, self.vehicle(file.1).unwrap_or(0), &|hash| self.word(hash))
        });
        let (handling, texts) = (self.all_handling(), self.texts());
        let known = vehicles::Known { words: &|hash| self.word(hash), models: &|hash| self.model(hash), texts: &|label| texts.get(&label).cloned(), handling: &|name| handling.of(name) };
        let made = all.json(&known);
        let list = made["vehicles"].as_array().or(made.as_array()).cloned().unwrap_or_default();
        self.list("vehicles.json", &made, &list)
    }

    fn all_weapons(&self) -> weapons::Weapons {
        self.filled(&self.data(), |all: &mut weapons::Weapons, _, contents, first| all.look(contents, first))
    }

    fn weapons(&self) -> Result<Vec<Value>> {
        let (all, words) = (self.all_weapons(), &|hash| self.word(hash));
        let list = all.json(words);
        self.list("weapons.json", &json!({ "weapons": list, "conditions": all.conditions(words) }), &list)
    }

    fn wardrobe(&self) -> Result<Vec<Value>> {
        let ending = self.ctx.exe.platform.ext("mt");
        let shared_name = "character_kits_streamed";
        let mut files = self.data();
        let is_shared = |file: &File| self.ctx.name(file.1).rsplit('/').next().is_some_and(|name| name.strip_suffix(&ending).unwrap_or(name) == shared_name);
        let shared = files.iter().find(|file| is_shared(file)).copied();
        let shared = shared.map(|(archive, entry)| clothes::Shared::read(&archive.read(&self.ctx.exe, entry)?, entry.first as usize)).transpose()?.unwrap_or_default();
        // how dirt looks is in one of the XML files of the game's graphics
        let dirt = self.each(&files.iter().filter(|file| file.1.first == 0 && kind::of(self.ctx.ending(file.1), &self.ctx.name(file.1)) == Some("data")).copied().collect::<Vec<_>>(), |_, contents, _| {
            const SECTION: &[u8] = b"<DirtDefinitions";
            if !contents.windows(SECTION.len()).any(|part| part == SECTION) { return Ok(None); }
            Ok(std::str::from_utf8(contents).ok().and_then(clothes::dirt))
        });
        files.retain(|file| file.0.label.rsplit('/').next().is_some_and(|label| label.starts_with(shared_name)));
        let mut rows = self.each(&files, |file, contents, first| {
            let kit = clothes::kit(contents, first, &shared, &|hash| self.word(hash), &|hash| self.model(hash))?;
            let path = self.path(file);
            let name = path.rsplit('/').next().unwrap_or(&path);
            let saved = self.save_json(&format!("{}.json", name.strip_suffix(&ending).unwrap_or(name)), &kit)?;
            let count = |list: &str| kit[list].as_array().map(Vec::len);
            Ok(Some(json!({ "path": path, "file": saved, "items": count("items"), "outfits": count("outfits") })))
        });
        if let Some(dirt) = dirt.first() { rows.push(json!({ "file": self.save_json("dirt.json", dirt)? })); }
        Ok(rows)
    }
}

/// The list of all textures in the game's stores.
fn textures(ctx: &Ctx, game: &Path) -> Result<Vec<Value>> {
    ensure!(game.is_dir(), "the list of textures needs the folder of the game, as they are not in archives");
    let stores = looks::open_stores(ctx, game);
    let mut twins: HashMap<u64, Vec<u64>> = HashMap::new();
    for (hash, stored) in stores.twins().filter(|(hash, stored)| hash != stored) { twins.entry(stored).or_default().push(hash); }
    let name = |hash: u64| ctx.names.get(hash).map_or_else(|| Value::Null, Value::from);
    let mut rows: Vec<Value> = stores.all().map(|(hash, entry, store)| {
        let (at, bytes) = store.place(entry).unwrap_or_default();
        let same: Vec<Value> = twins.remove(&hash).unwrap_or_default().into_iter().map(|other| json!({ "hash": format!("{other:016x}"), "name": name(other) })).collect();
        json!({
            "hash": format!("{hash:016x}"), "name": name(hash), "path": ctx.names.get(hash), "width": entry.width, "height": entry.height, "levels": entry.levels, "pictures": entry.pictures,
            "format": nyxara_formats::texture::format_name(entry.dxgi), "store": store.path.strip_prefix(game).unwrap_or(&store.path).to_string_lossy().replace('\\', "/"), "at": at, "bytes": bytes, "same": same,
        })
    }).collect();
    rows.sort_by(|a, b| a["hash"].as_str().cmp(&b["hash"].as_str()));
    for store in stores.files() {
        let [plain, zlib, blocks] = store.ways();
        eprintln!("{}: {} textures; chunks: {plain} not packed, {zlib} with zlib, {blocks} packed for textures", store.path.display(), store.textures.len());
    }
    Ok(rows)
}

fn job<'a>(ctx: &'a Ctx, place: &Path, to: Option<&'a Path>) -> Result<Job<'a>> {
    Ok(Job { ctx, archives: ctx.all(place)?, words: ctx.words()?, to, failed: AtomicUsize::new(0) })
}

pub fn run(ctx: &Ctx, options: &Options) -> Result<()> {
    if options.what == What::Textures {
        let rows = textures(ctx, &options.place)?;
        if rows.is_empty() { bail!("there are no texture stores in {}", options.place.display()) }
        return Job { ctx, archives: Vec::new(), words: HashMap::new(), to: options.to.as_deref(), failed: AtomicUsize::new(0) }.tell(rows);
    }
    let job = job(ctx, &options.place, options.to.as_deref())?;
    let rows = match options.what {
        What::Films => job.films(),
        What::Data => job.game_data(),
        What::Tables => job.tables(),
        What::Heights => job.heights(),
        What::Paths => job.paths(),
        What::Handling => job.handling(),
        What::Vehicles => job.vehicles(),
        What::Weapons => job.weapons(),
        What::Wardrobe => job.wardrobe(),
        What::World => job.survey(survey::WORLD),
        What::Lists => job.survey(survey::LISTS),
        What::Sounds => job.sounds(),
        What::Dialogue => job.dialogue(),
        What::Fonts => job.fonts(),
        What::Subtitles => job.subtitles(),
        What::Users => job.users(),
        What::Weather => job.weather(),
        What::Models => job.models(),
        What::Breaking => job.breaking(),
        What::Cloth => job.cloth(),
        What::Textures => unreachable!("done above"),
    }?;
    job.tell(rows)
}

/// The weapons with the parts that can be on them and their presets, for the window. They are kept beside the list of names until
/// the game's archive with them changes, because looking through that takes a while. Without `read` only what is kept counts.
pub fn known_weapons(ctx: &Ctx, game: &Path, read: bool) -> Result<Option<Value>> {
    const FORMAT: u32 = 1;
    let archive = game.join("packs.rpf");
    let about = std::fs::metadata(&archive).with_context(|| format!("reading {}", archive.display()))?;
    let when = about.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_secs());
    let stamp = format!("{FORMAT}:{}:{when}:{}", about.len(), ctx.names.len());
    let kept = ctx.names.path.as_ref().and_then(|list| list.parent()).map(|folder| folder.join("weapons.json"));
    let old = kept.as_ref().and_then(|file| std::fs::read(file).ok()).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if let Some(old) = old.filter(|old| old["stamp"] == stamp) { return Ok(Some(old)); }
    if !read { return Ok(None); }
    let job = job(ctx, &archive, None)?;
    let known = json!({ "stamp": stamp, "weapons": job.all_weapons().json(&|hash| job.word(hash)) });
    // it is only slower without the kept one
    if let Some(file) = kept { let _ = write(&file, |out| Ok(serde_json::to_writer(out, &known)?)); }
    Ok(Some(known))
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::{joaat_exact, name64};
    use nyxara_core::names::Names;
    use nyxara_core::testing::{archive, ctx, Folder};
    use nyxara_engine::collect::*;
    use nyxara_formats::pso::making::{item, Making, Put::*};

    const NAMES: &str = "movies/intro.bk2\ndata/handling\ndata/lines\ndata/world\nbroken\n";

    /// Game data with one record, which has a number.
    fn data() -> Vec<u8> {
        Making::default().class(joaat("CThing"), 8, &[(joaat_exact("fSpeed"), 0, 33, 0, 0), (joaat("other"), 4, 21, 0, 0)]).block(joaat("CThing"), &[Float(1.5), Word(joaat("sport"))]).file(1)
    }

    /// The smallest film there is: two pictures, no sound. It does not get smaller when it is packed.
    fn film() -> Vec<u8> {
        let numbers: [u32; 10] = [88, 2, 20, 2, 1280, 720, 30, 1, 0, 0];
        let places: [u32; 3] = [60 | 1, 80, 96];
        let mut film = b"KB2n".to_vec();
        film.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        film.extend([7; 4]);
        film.extend(places.iter().flat_map(|place| place.to_le_bytes()));
        film.extend((film.len()..96).map(|at| (at * 151) as u8));
        film
    }

    fn heights() -> Vec<u8> {
        let mut map = b"PAMH\x01\0\0\0".to_vec();
        map.extend(1u32.to_le_bytes());
        map.extend([1, 0, 1, 0]);
        map.extend([0f32, 0.0, 0.0, 8.0, 8.0, 255.0].iter().flat_map(|number| number.to_le_bytes()));
        map.extend(10u32.to_le_bytes());
        map.extend([0, 0, 1, 0, 0, 0, 0, 0, 200, 100]);
        map
    }

    fn game() -> (Folder, Ctx) {
        let (folder, mut ctx) = (Folder::new(), ctx());
        ctx.names = Names::load(Some(folder.file("names.txt", NAMES.as_bytes()))).unwrap();
        ctx.program = folder.file("game.exe", b"\0fSpeed\0sport\0CThing\0");
        let table = rbf::apply("<rbf version=\"1\"><Lines><Line content=\"vec2v_array\"><rbf-points>1, 2</rbf-points></Line></Lines></rbf>").unwrap();
        let files = [("movies/intro.bk2", film()), ("data/handling", data()), ("data/lines", table), ("data/world", heights()), ("broken", b"PSIN\0\0\0\x08LSCH\xFF\xFF\xFF\xFF".to_vec())];
        let files: Vec<(&str, &[u8])> = files.iter().map(|(name, bytes)| (*name, &bytes[..])).collect();
        folder.file("game/data.rpf", &archive(&ctx, &files));
        (folder, ctx)
    }

    /// Runs one collection, and gives the lines of its list.
    fn collected(folder: &Folder, ctx: &Ctx, what: What) -> Vec<Value> {
        let to = folder.0.join(format!("{what:?}"));
        run(ctx, &Options { what, place: folder.0.join("game"), to: Some(to.clone()) }).unwrap();
        let list = std::fs::read_to_string(to.join("index.jsonl")).unwrap_or_default();
        list.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    #[test]
    fn everything_of_one_sort() {
        let (folder, ctx) = game();
        let films = collected(&folder, &ctx, What::Films);
        assert_eq!((films.len(), &films[0]["file"], &films[0]["category"]), (1, &json!("movies/intro.bk2"), &json!("movies")));
        assert_eq!(std::fs::read(folder.0.join("Films/movies/intro.bk2")).unwrap(), film());

        let found = collected(&folder, &ctx, What::Data);
        assert_eq!((found.len(), &found[0]["file"]), (1, &json!("data.rpf/data/handling.json")));
        let saved: Value = serde_json::from_slice(&std::fs::read(folder.0.join("Data/data.rpf/data/handling.json")).unwrap()).unwrap();
        assert_eq!((&saved["root"]["$type"], &saved["root"]["fSpeed"]), (&json!("CThing"), &json!(1.5)));

        let tables = collected(&folder, &ctx, What::Tables);
        assert_eq!((tables.len(), &tables[0]["root"], &tables[0]["texts_as_bytes"]), (1, &json!("Lines"), &json!(0)));
        assert!(std::fs::read_to_string(folder.0.join("Tables/data.rpf/data/lines.xml")).unwrap().contains("1.0, 2.0"));

        let heights = collected(&folder, &ctx, What::Heights);
        assert_eq!((heights.len(), &heights[0]["metres_per_pixel"], heights[0]["files"].as_array().unwrap().len()), (1, &json!([8.0, 8.0]), 6));
        assert!(folder.0.join("Heights/world_lowest_16bit.png").is_file());

        // the game has none of these, and nothing is written then
        for what in [What::Paths, What::Handling, What::Vehicles, What::Weapons, What::Wardrobe, What::World, What::Lists, What::Sounds, What::Dialogue, What::Fonts, What::Subtitles, What::Users, What::Weather, What::Models, What::Breaking, What::Cloth] {
            assert!(collected(&folder, &ctx, what).is_empty(), "{what:?}");
            assert!(!std::fs::read_dir(folder.0.join(format!("{what:?}"))).is_ok_and(|mut files| files.next().is_some()), "{what:?}");
        }
    }

    #[test]
    fn a_file_for_each_sort_of_thing() {
        let (folder, ctx) = game();
        let point = |x: f32| [Float(x), Float(2.0), Float(3.0), Word(0), Float(90.0), Float(1.0), Word(0), Word(0)];
        let members = [(joaat_exact("vPos"), 0, 49, 0, 0), (joaat_exact("Direction"), 16, 33, 0, 0), (joaat_exact("fCoverHeight"), 20, 33, 0, 0)];
        let cover = Making::default().class(0x0BCB_00E4, 32, &members).block(0x0BCB_00E4, &[point(9.0), point(1.0)].concat()).file(1);
        folder.file("game/more.rpf", &archive(&ctx, &[("data/world", &cover)]));
        let found = collected(&folder, &ctx, What::World);
        assert_eq!((found.len(), &found[0]["path"], &found[0]["things"], &found[0]["model"]), (1, &json!("cover"), &json!(2), &json!("cover.glb")));
        let saved: Value = serde_json::from_slice(&std::fs::read(folder.0.join("World/cover.json")).unwrap()).unwrap();
        assert_eq!((&saved[0]["vPos"], &saved[1]["file"]), (&json!([1.0, 2.0, 3.0]), &json!("more.rpf/data/world")));
        assert!(std::fs::read(folder.0.join("World/cover.glb")).unwrap().starts_with(b"glTF"));
    }

    #[test]
    fn who_says_which_line() {
        let (folder, ctx) = game();
        // a line with its take and one text, whose label and cue are texts in the third block
        let (line, words) = (joaat("CLine"), joaat("CWords"));
        let made = Making::default().class(line, 24, &[(joaat_exact("Variation"), 0, 21, 0, 0), (0x53C6_B42D, 8, 82, 2, 0), item(5, words)])
            .class(words, 16, &[(0x66FB_3A21, 0, 66, 0, 0), (joaat_exact("Context"), 8, 66, 0, 0)])
            .block(line, &[Word(2), Word(0), Link(2, 0), Short(1), Short(1), Word(0)]).block(words, &[Link(3, 0), Link(3, 8)]).block(0x10, &[Raw(b"TALK_01\0CUE_AB\0\0".to_vec())]).file(1);
        folder.file("game/talk.rpf", &archive(&ctx, &[("data/world", &made)]));
        let found = collected(&folder, &ctx, What::Dialogue);
        assert_eq!((found.len(), &found[0]["label"], &found[0]["sound"], &found[0]["speaker"], &found[0]["from"]), (1, &json!("TALK_01"), &json!("CUE_AB_02"), &Value::Null, &json!("talk.rpf/data/world")));
        let saved: Value = serde_json::from_slice(&std::fs::read(folder.0.join("Dialogue/dialogue.json")).unwrap()).unwrap();
        assert_eq!(saved.as_array().unwrap().len(), 1);
    }

    /// `convert` knows a file by its first bytes, whatever its name.
    #[test]
    fn files_become_what_programs_open() {
        use nyxara_formats::convert;
        let (folder, ctx) = game();
        let presets = b"SPS1\x01\0\0\0\x051a/b\0\x07normal\0\x03";
        let film = rbf::apply("<rbf version=\"1\"><CMovieSubtitleContainer><pCutsceneEventArgsList><Item><cName>LINE</cName><fSubtitleDuration value=\"float:2.0\"/></Item></pCutsceneEventArgsList><pCutsceneEventList><Item><fTime value=\"float:1.0\"/><iEventArgsIndex value=\"int:0\"/></Item></pCutsceneEventList></CMovieSubtitleContainer></rbf>").unwrap();
        let file = folder.file("game/forms.rpf", &archive(&ctx, &[("a/presets", presets), ("a/film", &film)]));
        let out = folder.0.join("forms");
        // to change them, only the one that goes back
        for (editable, right) in [(false, &["srt", "xml", "json"][..]), (true, &["xml"])] {
            let out = out.join(editable.to_string());
            convert::run(&ctx, &convert::Options { path: file.to_string_lossy().into_owned(), out: out.clone(), recursive: false, dds: false, obj: false, editable, join: Vec::new(), skeleton: None, worn: 0 }).unwrap();
            let mut made: Vec<String> = nyxara_core::context::files_in(&out, true).unwrap().iter().map(|file| file.file_name().unwrap().to_string_lossy().into_owned()).collect();
            made.sort();
            assert_eq!(made.iter().map(|name| name.rsplit('.').next().unwrap()).collect::<Vec<_>>(), right, "{made:?}");
        }
    }

    #[test]
    fn subtitles_say_what_the_texts_have() {
        let (folder, ctx) = game();
        let table = rbf::apply("<rbf version=\"1\"><CMovieSubtitleContainer><TextBlockName>CLIP</TextBlockName><pCutsceneEventArgsList><Item><cName>LINE_01</cName><fSubtitleDuration value=\"float:2.0\"/></Item></pCutsceneEventArgsList><pCutsceneEventList><Item><fTime value=\"float:1.0\"/><iEventArgsIndex value=\"int:0\"/></Item></pCutsceneEventList></CMovieSubtitleContainer></rbf>").unwrap();
        folder.file("game/films.rpf", &archive(&ctx, &[("data/lines", &table)]));
        let found = collected(&folder, &ctx, What::Subtitles);
        assert_eq!((found.len(), &found[0]["lines"], &found[0]["known"]), (1, &json!(1), &json!(0)));
        assert!(std::fs::read_to_string(folder.0.join("Subtitles").join(found[0]["file"].as_str().unwrap())).unwrap().contains("00:00:01,000 --> 00:00:03,000\nLINE_01"));
    }

    #[test]
    fn sound_data_as_json() {
        let (folder, ctx) = game();
        // one curve called "sport", in a file with two empty lists behind its data
        let mut file: Vec<u8> = [25u32, 6, 0x045A_88EA].iter().flat_map(|number| number.to_le_bytes()).collect();
        file.extend([4, 0]);
        file.extend([4u32, 4, 1, joaat("sport"), 4].iter().flat_map(|number| number.to_le_bytes()));
        folder.file("game/audio.rpf", &archive(&ctx, &[("data/curves", &file)]));
        let found = collected(&folder, &ctx, What::Sounds);
        assert_eq!((found.len(), &found[0]["sort"], &found[0]["things"]), (1, &json!("curves"), &json!(1)));
        let made: Value = serde_json::from_slice(&std::fs::read(folder.0.join("Sounds").join(found[0]["file"].as_str().unwrap())).unwrap()).unwrap();
        assert_eq!((&made["objects"][0]["class"], &made["objects"][0]["size"]), (&json!(4), &json!(2)));
    }

    #[test]
    fn weather_and_light() {
        let (folder, ctx) = game();
        let clear = b"<timecycle_keyframe_data><cycle name=\"CLEAR\"><region name=\"GLOBAL\"><fog>1 2</fog></region></cycle></timecycle_keyframe_data>";
        let hours = b"<time_data><sample hour=\"0\" /><sample hour=\"12\" /></time_data>";
        let changes = b"<timecycle_modifier_data><modifier name=\"tunnel\"><fog>0 1</fog></modifier></timecycle_modifier_data>";
        folder.file("game/sky.rpf", &archive(&ctx, &[("a/clear", clear), ("a/again", clear), ("a/time", hours), ("a/changes", changes)]));
        let found = collected(&folder, &ctx, What::Weather);
        assert_eq!(found.iter().map(|row| row["file"].as_str().unwrap()).collect::<Vec<_>>(), ["weathers/CLEAR.json", "weathers/CLEAR (2).json", "changes.json", "hours.json"]);
        let saved = |name: &str| -> Value { serde_json::from_slice(&std::fs::read(folder.0.join("Weather").join(name)).unwrap()).unwrap() };
        assert_eq!((&saved("weathers/CLEAR.json")["hours"], &saved("changes.json")[0]["name"]), (&json!([0.0, 12.0]), &json!("tunnel")));
    }

    #[test]
    fn what_only_resources_have() {
        use nyxara_core::testing::plain_archive;
        let (folder, other) = game();
        let mut ctx = Ctx::new(nyxara_core::exe::Exe::with_exts(&["rpf", "zft", "ztyp"]));
        ctx.names = Names::load(Some(folder.file("more.txt", b"props/lamp\nmaps/types\n"))).unwrap();
        ctx.program = other.program;
        let (lamp, flag) = (breaking::making::lamp(), cloth::making::flag());
        let (types, first) = sizes::making::types(joaat("lamp"), None);
        folder.file("game/things.rpf", &plain_archive(vec![("props/lamp", Some(1), lamp.clone(), lamp.len() as u64), ("maps/types", Some(2), types, first), ("flag", Some(9), flag.clone(), flag.len() as u64)]));
        let broken = collected(&folder, &ctx, What::Breaking);
        assert_eq!((broken.len(), &broken[0]["mass"], &broken[0]["groups"], &broken[0]["file"]), (1, &json!(50.0), &json!(2), &json!("things.rpf/props/lamp.zft.json")));
        let cloth = collected(&folder, &ctx, What::Cloth);
        assert_eq!((cloth.len(), &cloth[0]["points"]), (1, &json!(4)));
        assert!(std::fs::read(folder.0.join("Cloth").join(cloth[0]["model"].as_str().unwrap())).unwrap().starts_with(b"glTF"));
        assert_eq!(collected(&folder, &ctx, What::Models).len(), 1);
        let models: Value = serde_json::from_slice(&std::fs::read(folder.0.join("Models/models.json")).unwrap()).unwrap();
        assert_eq!(models[0]["name"], "lamp");
        assert_eq!((&models[0]["file"], &models[0]["size"], &models[0]["from"]), (&json!("things.rpf/props/lamp.zft"), &json!([2.0, 4.0, 5.0]), &json!("things.rpf/maps/types.ztyp")));
    }

    #[test]
    fn a_list_alone_writes_nothing() {
        let (folder, ctx) = game();
        let before = std::fs::read_dir(&folder.0).unwrap().count();
        run(&ctx, &Options { what: What::Data, place: folder.0.join("game/data.rpf"), to: None }).unwrap();
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), before);
        // without the folder of the game there are no stores
        assert!(run(&ctx, &Options { what: What::Textures, place: folder.0.join("game/data.rpf"), to: None }).is_err());
        assert_eq!(ctx.names.get(name64("broken")), Some("broken"));
    }
}
