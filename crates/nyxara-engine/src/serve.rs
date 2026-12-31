//! `nyxara --engine serve <game>`: stays open and answers requests, so that a window does not start the program again for every
//! model, texture or sound. One JSON object a line comes in on stdin: `{"id": 7, "do": "mesh", "path": "…"}`. For each, one
//! line goes out on stdout, `{"id": 7, "ok": true, "n": 1234}`, followed by that many bytes. It ends with stdin.
//!
//! - `mesh` {path} a model for a graphics card: see `mesh`
//! - `tex` {hash, most, raw} a texture with its smaller versions, as the card takes it, or as plain pixels
//! - `parts` {path} what a model is made of: its textures, where each is stored, its size and counts, and with `shown` the
//!   name of the more detailed version that these are of, if there is one
//! - `save` {hash, kind} a texture as a `png` or `dds` file
//! - `sounds` {path} the streams of a sound bank; `banks` {paths} how many and how long, for a list of them
//! - `sound` {path, at, wav} one stream as Ogg Opus, or as WAV
//! - `glb` {path, worn, whole} a model with its pictures and colours as glTF, in its most detailed version, a weapon as worn
//!   as that (0 new, 100 worn), with `whole` nothing for what is not put together from parts; the file with the bones of a
//!   character gives that character, dressed; `group` {paths} several in one, standing still
//!   `parts` [{slot, model}] puts other parts on a weapon, null for none, and with `only` no others; `full` adds all that the
//!   file says of each vertex and surface, for other programs, and `moves` [[path, clip], …] animations. With `obj` it comes as OBJ
//!   with its materials and pictures: how long the list of files is, the list [[name, length], …], and the files
//! - `weapon_parts` {path, read} what can be on a weapon, by slots, and its presets
//! - `scene` {items: [{path, name, place, turn, scale}]} many models as one glTF file, each at its place
//! - `people` every character and how many outfits it has; `person` {name, outfit, hair} one of them dressed, as glTF. `hair` is `cards`
//!   for hair as cards; `lines` and `alembic` give only the hair, as lines in glTF or as Alembic curves
//! - `clips` {paths, pieces} the clips of clip dictionaries: names, seconds and how many pieces, or with `pieces` how long each is
//! - `moves` {path} what each clip of a dictionary moves, and which animals it is for; `motion` {path, clip} how it moves
//! - `stagings` {paths} who and what plays in cutscenes, when which camera films and who is not seen (`cutscene.rs`)
//! - `layer` {kind, paths} collision or navigation meshes as one shape
//! - `film` {path} what a film is: its size, length and sound tracks
//! - `search` {index, words, below, most} files of the game (`nyxara_index::query` says how to look for them), the best first;
//!   `texts` {index, words, languages, most} what the game says and shows

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::{hash, rpf::{Archive, Entry}, short::Kind, Ctx};
use nyxara_formats::bink::{self, Film};
use nyxara_formats::looks::{self, Source};
use nyxara_formats::script::{Natives, Script};
use nyxara_formats::stores::Stores;
use nyxara_formats::{awc, cutscene, dds, hair, model, scene, shapes, surface, texture, wardrobe, weapon};
use nyxara_index::{query::Query, search};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

struct Desk<'a> {
    ctx: &'a Ctx,
    game: &'a Path,
    stores: OnceLock<Stores>,
    open: Mutex<Vec<(String, Arc<Archive>)>>,
    racks: OnceLock<Result<wardrobe::Racks, String>>,
    bodies: OnceLock<scene::Bodies>,
    last_beside: Mutex<Option<(String, Arc<scene::Beside>)>>,
}

const KEPT: usize = 48;
/// What the names of a model's more detailed versions end with, the best first.
const DETAILS: [&str; 2] = ["_hi", "_mid"];

impl Desk<'_> {
    fn stores(&self) -> &Stores {
        self.stores.get_or_init(|| looks::open_stores(self.ctx, self.game))
    }

    /// The character whose bones a file has, and how it can be dressed. The file has no shape that one could look at.
    fn character<'p>(&self, path: &'p str) -> Option<(&'p str, Vec<Vec<wardrobe::Part>>)> {
        let (folder, file) = path.rsplit_once('/')?;
        let name = file.rsplit_once('.')?.0;
        let people = &looks::wardrobe(self.ctx, self.game).people;
        let who = folder.ends_with("/metaped_fragments.rpf").then(|| people.binary_search_by(|p| p.0.as_str().cmp(name)).ok())??;
        Some((name, wardrobe::looks(name, &people[who].1, |h| self.ctx.names.get(h)))).filter(|x| !x.1.is_empty())
    }

    /// The first outfit to go out in, else the one with the most parts.
    fn fullest(&self, outfits: &[Vec<wardrobe::Part>]) -> usize {
        let named = |p: &wardrobe::Part| self.ctx.names.get(p.model).unwrap_or_default().to_string();
        outfits.iter().position(|x| wardrobe::whole(&x.iter().map(named).collect::<Vec<_>>())).unwrap_or_else(|| outfits.iter().enumerate().max_by_key(|x| x.1.len()).map_or(0, |x| x.0))
    }

    /// A character in one of its outfits, as glTF, or only its hair.
    fn person(&self, name: &str, outfit: usize, outfits: &[Vec<wardrobe::Part>], q: &Value) -> Result<Vec<u8>> {
        let parts = outfits.get(outfit).context("no such outfit")?;
        let racks = self.racks.get_or_init(|| wardrobe::Racks::open(self.ctx, self.game).map_err(|e| format!("{e:#}"))).as_ref().map_err(|e| nyxara_core::error::anyhow!("{e}"))?;
        let form = match q["hair"].as_str() {
            None | Some("ribbons") => hair::As::Ribbons,
            Some("cards") => hair::As::Cards,
            Some("lines" | "alembic") => hair::As::Hairs,
            Some(other) => bail!("hair cannot be {other}"),
        };
        let (ds, hairs) = looks::with_stores(self.ctx, self.game, |s| { s.viewing = true; wardrobe::wear_as(self.ctx, self.game, racks, looks::wardrobe(self.ctx, self.game), name, parts, form, s) })?;
        if form != hair::As::Hairs { return self.glb(ds, name, None, q); }
        ensure!(hairs.iter().any(|part| !part.hairs.is_empty()), "this character has no hair of its own");
        let bones = ds.iter().map(|drawable| &drawable.bones[..]).max_by_key(|bones| bones.len()).unwrap_or_default();
        if q["hair"] == "alembic" { hair::curves::alembic(name, &hairs) } else { hair::curves::gltf(name, &hairs, bones) }
    }

    /// An entry by its path. The archives last used stay open, because reading their tables is most of the work.
    fn entry(&self, path: &str) -> Result<(Arc<Archive>, Entry)> {
        let (dir, name) = path.rsplit_once('/').context("not a path in an archive")?;
        let known = self.open.lock().unwrap().iter().find(|x| x.0 == dir).map(|x| x.1.clone());
        let a = match known {
            Some(a) => Some(a),
            None => match self.ctx.open(dir) {
                Ok((a, None)) => Some(Arc::new(a)),
                _ => None, // a name that holds a slash of its own
            },
        };
        if let Some(a) = a {
            let found = self.ctx.find(&a, name).map(|i| a.entries[i].clone());
            let mut open = self.open.lock().unwrap();
            open.retain(|x| x.0 != dir);
            open.push((dir.to_string(), a.clone()));
            if open.len() > KEPT {
                open.remove(0);
            }
            if let Some(e) = found {
                return Ok((a, e));
            }
        }
        let (a, e) = self.ctx.open(path)?;
        Ok((Arc::new(a), e.context("this is an archive, not a file")?))
    }

    fn read(&self, path: &str) -> Result<(Vec<u8>, usize, String)> {
        let (a, e) = self.entry(path)?;
        Ok((a.read(&self.ctx.exe, &e)?, e.first as usize, self.ctx.name(&e)))
    }

    /// The most detailed version of a model. Weapons, their parts and ammunition, vehicles and what is put on them are in
    /// the game up to three times, side by side: `name`, which is what is seen of them far away, `name_mid` and `name_hi`.
    /// Whoever opens the first wants to see the thing itself. A file that is one of the others is shown as it is.
    fn detailed(&self, path: &str) -> String {
        let Some((stem, ending)) = path.rsplit_once('.').filter(|(stem, _)| !DETAILS.iter().any(|detail| stem.ends_with(detail))) else { return path.to_string() };
        let size = |path: &str| self.entry(path).map(|(_, entry)| entry.size).ok();
        let [best, middle] = DETAILS.map(|detail| format!("{stem}{detail}.{ending}"));
        // a few buildings have a `_mid` that is less than the model itself
        if size(&best).is_some() { best } else if size(&middle) > size(path) { middle } else { path.to_string() }
    }

    /// The files beside a clip dictionary: the longer ones keep some of their animations there, numbered from 1. The last
    /// ones are kept, because everybody in a scene moves by them.
    fn beside(&self, path: &str) -> Arc<scene::Beside> {
        if let Some(kept) = self.last_beside.lock().unwrap().as_ref().filter(|kept| kept.0 == path) {
            return kept.1.clone();
        }
        let stem = path.rsplit_once('.').map_or(path, |x| x.0);
        let end = self.ctx.exe.platform.ext("ad");
        // one of the game's scenes has files that somebody meant to give their right name
        let files = ["", "fixme"].iter().map(|more| (1..400).map_while(|i| self.read(&format!("{stem}{more}-{i}{end}")).ok().map(|x| x.0)).collect::<Vec<_>>()).find(|files| !files.is_empty()).unwrap_or_default();
        let beside = Arc::new(scene::Beside::new(files));
        *self.last_beside.lock().unwrap() = Some((path.to_string(), beside.clone()));
        beside
    }

    fn answer(&self, q: &Value) -> Result<Vec<u8>> {
        let text = |k: &str| q[k].as_str().with_context(|| format!("`{k}` is missing"));
        let hash = || u64::from_str_radix(text("hash")?, 16).context("not a texture number");
        match text("do")? {
            "mesh" => {
                let (path, member) = part(text("path")?);
                let (d, virt, name) = self.read(path)?;
                let mut ds = one(model::drawables(&d, virt)?, &d, virt, member)?;
                model::whole(&mut ds);
                if ds.len() > 1 {
                    ds.retain(|x| !model::is_stand_in_box(x));
                }
                if name.ends_with(&self.ctx.exe.platform.ext("ft")) {
                    ds.truncate(1); // a fragment's first drawable is the whole thing, the others are its broken pieces
                }
                if let Some(whole) = self.weapon(&mut ds, path, &name, &[], false) {
                    return mesh(&whole);
                }
                looks::with_stores(self.ctx, self.game, |s| model::settle_terrain(&mut ds, &d, virt, s));
                mesh(&ds)
            }
            "glb" => surface::worn(q["worn"].as_f64().unwrap_or(0.0) as f32 / 100.0, || {
                let (path, member) = part(text("path")?);
                if let Some((name, outfits)) = self.character(path).filter(|_| member.is_none()) {
                    return self.person(name, self.fullest(&outfits), &outfits, q);
                }
                let path = &self.detailed(path);
                let (d, virt, name) = self.read(path)?;
                let mut ds = one(model::drawables(&d, virt)?, &d, virt, member)?;
                if ds.is_empty() {
                    bail!("this model has no shape");
                }
                // a model that is saved as it is may come back into the game, which wants its shapes where the file has them
                let kept = q["full"] == true && q["obj"] != true && q["moves"].as_array().is_none_or(Vec::is_empty);
                if !kept {
                    model::whole(&mut ds);
                    if ds.iter().all(|drawable| drawable.geometries.is_empty()) {
                        bail!("this model has no shape");
                    }
                    model::hang(&mut ds);
                }
                let wishes: Vec<weapon::Wish> = q["parts"].as_array().into_iter().flatten().filter_map(|part| {
                    Some(weapon::Wish { slot: part["slot"].as_str()?.to_string(), model: part["model"].as_str().map(str::to_string) })
                }).collect();
                if let Some(whole) = self.weapon(&mut ds, path, &name, &wishes, q["only"] == true) {
                    return self.glb(whole, &name, None, q);
                }
                if q["whole"] == true {
                    return Ok(Vec::new());
                }
                let own = ds.len();
                let wheels = looks::with_stores(self.ctx, self.game, |s| { s.viewing = true; nyxara_formats::vehicle::wheels_of(&self.ctx.exe, self.game, &name, &d, virt, &ds, &self.ctx.names, Some(s)) });
                ds.extend(wheels);
                self.glb(ds, &name, Some(Source { contents: &d, first: virt, own }), q)
            }),
            "scene" => self.scene(q["items"].as_array().context("`items` is missing")?),
            "weapon_parts" => self.weapon_parts(text("path")?, q["read"] == true),
            "group" => {
                let mut all = Vec::new();
                for p in q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str) {
                    let (p, member) = part(p);
                    let Ok((d, virt, name)) = self.read(p) else { continue };
                    let Ok(mut ds) = model::drawables(&d, virt).and_then(|ds| one(ds, &d, virt, member)) else { continue };
                    looks::with_stores(self.ctx, self.game, |s| { s.viewing = true; surface::finish(self.ctx, self.game, &mut ds, &d, virt, &name, None, s) });
                    all.extend(ds.into_iter().map(|d| wardrobe::still(d, &name)));
                }
                self.glb(all, "group", None, q)
            }
            "people" => {
                let w = looks::wardrobe(self.ctx, self.game);
                let named = |p: &wardrobe::Part| self.ctx.names.get(p.model).unwrap_or_default().to_string();
                Ok(serde_json::to_vec(&w.people.iter().map(|(n, o)| {
                    let o = &wardrobe::looks(n, o, |h| self.ctx.names.get(h));
                    // whose head it is says who somebody is that has no name
                    let parts: Vec<String> = o.iter().max_by_key(|x| x.len()).map(|x| x.iter().map(named).collect()).unwrap_or_default();
                    let own = parts.iter().find_map(|p| p.strip_prefix("cs_").and_then(|p| p.split_once("_head_")).map(|p| p.0.to_string()));
                    json!([n, o.len(), self.fullest(o), own, wardrobe::frames(n, &parts).pop()])
                }).collect::<Vec<_>>())?)
            }
            "garment" => {
                let name = text("name")?;
                let racks = self.racks.get_or_init(|| wardrobe::Racks::open(self.ctx, self.game).map_err(|e| format!("{e:#}"))).as_ref().map_err(|e| nyxara_core::error::anyhow!("{e}"))?;
                let ways = nyxara_formats::surface::colourways(self.ctx, self.game, name);
                // colour 0 is the garment as its own pictures show it, 1… its colourways
                let preset = q["colour"].as_u64().filter(|&i| i > 0).and_then(|i| ways.get(i as usize - 1)).copied().unwrap_or(0);
                let ds = looks::with_stores(self.ctx, self.game, |s| { s.viewing = true; wardrobe::try_on(self.ctx, self.game, racks, looks::wardrobe(self.ctx, self.game), name, preset, s) })?;
                self.glb(ds, name, None, q)
            }
            "colours" => Ok(serde_json::to_vec(&json!(1 + nyxara_formats::surface::colourways(self.ctx, self.game, text("name")?).len()))?),
            "person" => {
                let (w, name) = (looks::wardrobe(self.ctx, self.game), text("name")?);
                let who = w.people.binary_search_by(|p| p.0.as_str().cmp(name)).ok().map(|i| &w.people[i]).context("no such character")?;
                self.person(name, q["outfit"].as_u64().unwrap_or(0) as usize, &wardrobe::looks(name, &who.1, |h| self.ctx.names.get(h)), q)
            }
            "clips" => {
                use rayon::prelude::*;
                let paths: Vec<&str> = q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str).collect();
                let list: Vec<Value> = paths.par_iter().map(|p| {
                    let Ok((d, ..)) = self.read(p) else { return json!(null) };
                    json!(scene::clips(&d).iter().map(|c| json!([c.name, (c.length * 1000.0).round() / 1000.0, if q["pieces"] == true { json!(c.pieces.iter().map(|p| (p.0 * 1000.0).round() / 1000.0).collect::<Vec<_>>()) } else { json!(c.pieces.len()) }])).collect::<Vec<_>>())
                }).collect();
                Ok(serde_json::to_vec(&list)?)
            }
            "stagings" => {
                use rayon::prelude::*;
                let paths: Vec<&str> = q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str).collect();
                let named = |list: &[(u32, u64)]| -> Vec<Value> { list.iter().map(|(key, model)| json!([key, self.ctx.names.get(*model).map_or_else(|| format!("{model:016x}"), str::to_string)])).collect() };
                let list: Vec<Value> = paths.par_iter().map(|path| {
                    // its clips are in the dictionary of the same name
                    let stem = path.rsplit('/').next().unwrap_or(path).rsplit_once('.').map_or("", |parts| parts.0);
                    let dictionary = hash::joaat(&format!("cin@{stem}"));
                    let Ok(staging) = self.read(path).and_then(|(contents, first, _)| cutscene::staging(&contents, first, dictionary)) else { return json!(null) };
                    let shots: Vec<_> = staging.shots.iter().map(|shot| (shot.from, shot.to, shot.camera, shot.at)).collect();
                    json!({ "origin": staging.origin, "people": named(&staging.people), "things": named(&staging.things), "shots": shots, "hidden": staging.hidden, "stands": staging.stands })
                }).collect();
                Ok(serde_json::to_vec(&list)?)
            }
            // what each clip of a dictionary moves, and for the clips of animals which animals have such bones
            "moves" => {
                let path = text("path")?;
                let place = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
                let (d, ..) = self.read(path)?;
                let beside = self.beside(path);
                let bodies = self.bodies.get_or_init(|| wardrobe::bodies(self.ctx, self.game).unwrap_or_else(|error| {
                    eprintln!("the skeletons cannot be read: {error:#}");
                    scene::Bodies::default()
                }));
                let mut animal = HashSet::new();
                let list: Vec<Value> = scene::clips(&d).iter().map(|clip| {
                    let (tracks, lost) = scene::tracks(&d, clip, &beside);
                    let (moves, bones) = bodies.moves(&tracks, place.contains("creature"));
                    if moves == scene::Moves::Animal {
                        animal.extend(bones);
                    }
                    json!([clip.name, (clip.length * 1000.0).round() / 1000.0, moves.name(), lost])
                }).collect();
                let animals = if animal.is_empty() { Vec::new() } else { bodies.animals(&animal, &place) };
                Ok(serde_json::to_vec(&json!({ "clips": list, "animals": animals }))?)
            }
            "motion" => {
                let path = text("path")?;
                let (d, ..) = self.read(path)?;
                scene::motion(&d, text("clip")?, &self.beside(path))
            }
            "tex" => self.tex(hash()?, q["most"].as_u64().unwrap_or(512) as u32, q["raw"] == true),
            // several at once: each with its length before it (nothing for one that can't be read), on a multiple of four
            "texs" => {
                use rayon::prelude::*;
                let all: Vec<(u64, u32, bool)> = q["all"].as_array().context("`all` is missing")?.iter().filter_map(|x| Some((u64::from_str_radix(x[0].as_str()?, 16).ok()?, x[1].as_u64()? as u32, x[2] == true))).collect();
                let read: Vec<Vec<u8>> = all.par_iter().map(|&(h, most, raw)| self.tex(h, most, raw).unwrap_or_default()).collect();
                let mut out = Vec::new();
                for t in read {
                    out.extend((t.len() as u32).to_le_bytes());
                    out.extend_from_slice(&t);
                    out.resize(out.len().next_multiple_of(4), 0);
                }
                Ok(out)
            }
            "parts" => self.parts(text("path")?),
            "save" => {
                let t = self.stores().find(hash()?).context("no texture store of your game holds this texture")?;
                if text("kind")? == "dds" {
                    return Ok(dds::write(&t, &[t.all_levels()?]));
                }
                t.png()
            }
            "sounds" => {
                let (d, _, _) = self.read(text("path")?)?;
                let list: Vec<Value> = awc::streams(&d)?.iter().enumerate().map(|(i, s)| {
                    let len = s.length();
                    json!([i, format!("0x{:08X}", s.hash), len.map_or(1, |l| l.1), len.map(|l| (l.0 * 1000.0).round() / 1000.0), s.codec, s.channel, self.ctx.short.get(s.hash, Kind::Sound)])
                }).collect();
                Ok(serde_json::to_vec(&list)?)
            }
            "banks" => {
                use rayon::prelude::*;
                let paths: Vec<&str> = q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str).collect();
                let list: Vec<Value> = paths.par_iter().map(|p| {
                    let Ok(s) = self.read(p).and_then(|d| awc::streams(&d.0)) else { return json!([0, null]) };
                    json!([s.len(), s.iter().filter_map(awc::Stream::length).map(|l| l.0).sum::<f64>().round()])
                }).collect();
                Ok(serde_json::to_vec(&list)?)
            }
            "sound" => {
                let (d, _, _) = self.read(text("path")?)?;
                let list = awc::streams(&d)?;
                let s = list.get(q["at"].as_u64().unwrap_or(0) as usize).context("this bank has no such sound")?;
                let Some((form, file)) = s.file()? else {
                    bail!("This sound is kept in a form that is not known yet (codec 0x{:02X}).", s.codec);
                };
                if form == "opus" && q["wav"] == true { s.wav() } else { Ok(file) }
            }
            "film" => {
                let (archive, entry) = self.entry(text("path")?)?;
                Ok(serde_json::to_vec(&film(&archive, &entry)?.as_json())?)
            }
            "search" => {
                let most = q["most"].as_u64().unwrap_or(1000) as usize;
                let (hits, more) = search::files(Path::new(text("index")?), &Query::read(text("words")?)?, q["below"].as_str().unwrap_or_default(), most)?;
                let rows: Vec<Value> = hits.iter().map(|hit| json!([hit.folder, hit.name, hit.ending, hit.size, hit.stored, hit.at, hit.hash, hit.known])).collect();
                Ok(serde_json::to_vec(&json!({ "rows": rows, "more": more }))?)
            }
            "texts" => {
                let languages: Vec<String> = q["languages"].as_array().into_iter().flatten().filter_map(|one| Some(one.as_str()?.to_string())).collect();
                let most = q["most"].as_u64().unwrap_or(1000) as usize;
                Ok(serde_json::to_vec(&search::texts(Path::new(text("index")?), text("words")?, &languages, most)?)?)
            }
            "layer" => {
                let mut parts = Vec::new();
                for (i, p) in q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str).enumerate() {
                    let Ok((d, virt, name)) = self.read(p) else { continue };
                    if text("kind")? == "nav" {
                        if let Ok(n) = nyxara_formats::navmesh::read(&d, virt) {
                            parts.extend(shapes::navmesh_sorts(&name, n));
                        }
                    } else if let Ok(m) = nyxara_formats::bound::meshes(&d, virt) {
                        parts.extend(shapes::collision(&name, m, i));
                    }
                }
                Ok(triangles(&parts))
            }
            "script" => {
                let (d, _, _) = self.read(text("path")?)?;
                let (script, names) = (Script::read(&d)?, natives_of(q["natives"].as_str()));
                let calls: Vec<Value> = script.calls().into_iter().map(|(h, n)| json!([format!("{h:x}"), names.0.get(&h), n])).collect();
                Ok(serde_json::to_vec(&json!({
                    "asm": script.listing(&names)?,
                    "code": script.program(&names)?,
                    "calls": calls,
                }))?)
            }
            "native_calls" => {
                use rayon::prelude::*;
                let names = natives_of(q["natives"].as_str());
                let paths: Vec<&str> = q["paths"].as_array().context("`paths` is missing")?.iter().filter_map(Value::as_str).collect();
                let list: Vec<Value> = paths.par_iter().map(|p| match self.read(p).and_then(|(d, _, _)| Ok(Script::read(&d)?.calls())) {
                    Ok(c) => json!([p, c.into_iter().map(|(h, n)| json!([format!("{h:x}"), n])).collect::<Vec<_>>()]),
                    Err(e) => json!([p, null, format!("{e:#}")]),
                }).collect();
                let named: serde_json::Map<String, Value> = names.0.iter().map(|(h, n)| (format!("{h:x}"), json!(n))).collect();
                Ok(serde_json::to_vec(&json!({ "programs": list, "names": named }))?)
            }
            "inspect" => {
                let path = text("path")?;
                let (a, e) = self.entry(path)?;
                let d = a.read(&self.ctx.exe, &e)?;
                let name = self.ctx.name(&e);
                let words = self.words();
                let look = |h: u32| words.get(&h).cloned();
                let virt = e.first;
                let (kind, text_form): (&str, Option<String>) = if d.starts_with(b"PSIN") {
                    ("PSIN data", nyxara_formats::pso::in_words(&d, &look).ok())
                } else if nyxara_formats::script::is_program(&d) {
                    ("Script program", Script::read(&d).and_then(|s| s.listing(&natives_of(q["natives"].as_str()))).ok())
                } else if nyxara_formats::fxdb::is_fxdb(&d) {
                    ("Effect database (FXDB)", nyxara_formats::fxdb::to_json(&d, &look).ok().and_then(|f| serde_json::to_string_pretty(&f).ok()))
                } else if d.starts_with(nyxara_formats::rbf::MAGIC) {
                    ("RBF0 data", nyxara_formats::rbf::to_xml(&d).ok())
                } else if d.starts_with(b"ADAT") || awc::streams(&d).is_ok() {
                    ("Audio bank (AWC)", awc::streams(&d).ok().map(|s| s.iter().enumerate().map(|(i, s)| format!("{i:4}  0x{:08X}  codec 0x{:02X}  {}", s.hash, s.codec, s.length().map_or(String::new(), |l| format!("{:.2} s", l.0)))).collect::<Vec<_>>().join("\n")))
                } else if virt > 0 {
                    match nyxara_formats::pso::to_xml(&d, virt, &look) {
                        Ok(Some(x)) => ("PSO resource", Some(x)),
                        _ => ("Resource", None),
                    }
                } else {
                    ("File", None)
                };
                let p64 = |o: usize| d.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
                let pointers: Vec<String> = if virt > 0 { (0..16).filter_map(|k| p64(8 * k)).map(|v| format!("0x{v:016X}")).collect() } else { Vec::new() };
                let shown = text_form.map(|mut x| {
                    if x.len() > 600_000 {
                        let mut cut = 600_000;
                        while !x.is_char_boundary(cut) { cut -= 1; }
                        x.truncate(cut);
                        x.push_str("\n… (the rest is left out here: save a readable copy to see all of it)");
                    }
                    x
                });
                Ok(serde_json::to_vec(&json!({
                    "name": name, "kind": kind, "type": e.kind, "size": e.size, "stored": e.stored, "virtual": virt, "physical": if virt > 0 { e.size - virt } else { 0 },
                    "compressed": !e.chunks.is_empty() || e.stored != e.size, "encrypted": e.cipher.is_some(), "digest": e.digest.map(|v| format!("{v:016X}")),
                    "magic": d.get(..4).map(|b| b.iter().map(|c| if c.is_ascii_graphic() { *c as char } else { '.' }).collect::<String>()),
                    "head": d.iter().take(256).map(|b| format!("{b:02x}")).collect::<String>(), "pointers": pointers, "text": shown,
                }))?)
            }
            "paints" => {
                let list: Vec<Value> = q["names"].as_array().context("`names` is missing")?.iter().filter_map(Value::as_str).map(|n| {
                    match nyxara_formats::vehicle::paint_shown(&self.ctx.exe, self.game, n) {
                        Ok(Some(c)) => json!([n, format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]), c[3]]),
                        _ => json!([n, null, null]),
                    }
                }).collect();
                Ok(serde_json::to_vec(&list)?)
            }
            "texinfo" => {
                let h = hash()?;
                let held = self.stores().describe(h).context("no texture store holds it")?;
                // reading the pixels takes longer than all the rest
                let numbers = if q["numbers"] == true { self.stores().numbers(h) } else { None };
                let channels = numbers.as_ref().map(|(_, channels)| channels.iter().map(|[least, most, middle]| json!({ "least": least, "most": most, "middle": middle })).collect::<Value>());
                Ok(serde_json::to_vec(&json!({ "hash": format!("{h:016x}"), "name": self.ctx.names.get(h), "w": held.0, "h": held.1, "form": held.2, "levels": held.3,
                    "file": held.4.strip_prefix(self.game).unwrap_or(&held.4).to_string_lossy().replace('\\', "/"), "bytes": held.5, "shown_level": numbers.as_ref().map(|numbers| numbers.0), "channels": channels }))?)
            }
            "things" => {
                let (d, virt, _) = self.read(text("path")?)?;
                let list = nyxara_formats::mapedit::things(&d, virt)?;
                Ok(serde_json::to_vec(&list.iter().map(|t| json!([
                    format!("{:016x}", t.model), self.ctx.names.get(t.model), t.pos, t.rot, t.scale, t.reach, t.ok,
                ])).collect::<Vec<_>>())?)
            }
            "map_edit" => {
                let (d, virt, _) = self.read(text("path")?)?;
                let f3 = |v: &Value| -> Option<[f32; 3]> { let a = v.as_array()?; Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32]) };
                let changes: Vec<nyxara_formats::mapedit::Change> = q["changes"].as_array().context("`changes` is missing")?.iter().map(|c| nyxara_formats::mapedit::Change {
                    i: c["i"].as_u64().unwrap_or(u64::MAX) as usize,
                    pos: f3(&c["pos"]),
                    rot: c["heading"].as_f64().map(|h| nyxara_formats::mapedit::heading(h as f32)),
                    scale: c["scale"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])),
                    model: c["model"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string),
                    reach: c["reach"].as_f64().map(|v| v as f32),
                    copy: c["copy"] == true,
                    delete: c["delete"] == true,
                }).collect();
                Ok(nyxara_formats::mapedit::edit(&d, virt as u64, &changes)?.into_bytes())
            }
            other => bail!("{other} is not known"),
        }
    }

    /// `NXT1`, u32 form (1 BC1, 2 BC2, 3 BC3, 4 BC4, 5 BC5, 7 BC7, 0 plain RGBA), then for each size, the largest first:
    /// u32 width, height, bytes, and the bytes. Sizes above `most` are left out.
    fn tex(&self, hash: u64, most: u32, raw: bool) -> Result<Vec<u8>> {
        let t = self.stores().find(hash).context("no texture store holds it")?;
        let levels = t.all_levels()?;
        let form = match t.format.dds { 70..=72 => 1u32, 73..=75 => 2, 76..=78 => 3, 79..=81 => 4, 82..=84 => 5, 97..=99 => 7, _ => 0 };
        let skip = (0..levels.len()).find(|&i| (t.width >> i).max(t.height >> i) <= most).unwrap_or(levels.len() - 1);
        let mut out = b"NXT1".to_vec();
        out.extend((if raw { 0 } else { form }).to_le_bytes());
        for (i, l) in levels.iter().enumerate().skip(skip) {
            let (w, h) = ((t.width >> i).max(1), (t.height >> i).max(1));
            let px;
            let bytes: &[u8] = if raw || form == 0 {
                px = texture::decode(t.format.dds, w, h, l.clone())?.rgba();
                &px
            } else {
                l
            };
            [w, h, bytes.len() as u32].iter().for_each(|v| out.extend(v.to_le_bytes()));
            out.extend_from_slice(bytes);
            if raw || form == 0 {
                break; // the card makes the smaller sizes itself
            }
        }
        Ok(out)
    }

    /// A weapon's own model is a stand-in that its parts sit on (`weapon.rs`): the weapon put together from its first
    /// parts, or with those that are wished for, with their textures and colours; None for any other model, or a weapon of which
    /// no part is found.
    fn weapon(&self, ds: &mut [model::Drawable], path: &str, name: &str, wishes: &[weapon::Wish], only: bool) -> Option<Vec<model::Drawable>> {
        if !surface::is_weapon(name) {
            return None;
        }
        let words = self.words();
        let named = |ds: &mut [model::Drawable]| {
            for b in ds.iter_mut().flat_map(|d| &mut d.bones).filter(|b| b.name.is_empty()) {
                b.name = words.get(&b.hash).cloned().unwrap_or_default();
            }
        };
        named(ds);
        if !weapon::is_whole(ds) {
            return None;
        }
        let dir = path.rsplit_once('/')?.0;
        let ft = self.ctx.exe.platform.ext("ft");
        let fetch = |stem: &str| {
            [ft.clone(), self.ctx.exe.platform.ext("dr")].iter().find_map(|ext| {
                let (d, virt, name) = self.read(&format!("{dir}/{stem}{ext}")).ok()?;
                let mut ds = model::drawables(&d, virt).ok().filter(|ds| !ds.is_empty())?;
                if ds.len() > 1 {
                    ds.retain(|x| !model::is_stand_in_box(x));
                }
                if name.ends_with(&ft) {
                    ds.truncate(1);
                }
                named(&mut ds);
                looks::with_stores(self.ctx, self.game, |s| { s.viewing = true; surface::finish(self.ctx, self.game, &mut ds, &d, virt, &name, None, s) });
                Some(ds)
            })
        };
        let whole = weapon::assemble_with(ds, name, wishes, only, fetch);
        for slot in &whole.missing { eprintln!("{name}: there is no place or no part for {slot}"); }
        // with no part found the stand-in is all there is
        (!whole.drawables.is_empty()).then_some(whole.drawables)
    }

    /// What can be on a weapon: for each slot the parts that lie beside it, and what the game's data has for it if that was read
    /// already or `read` asks for it, which takes a while the first time.
    fn weapon_parts(&self, path: &str, read: bool) -> Result<Vec<u8>> {
        let (archive, entry) = self.entry(path)?;
        let name = self.ctx.name(&entry);
        let known = nyxara_engine::collect::known_weapons(self.ctx, self.game, read).inspect_err(|error| eprintln!("the game's data about weapons: {error:#}")).ok().flatten();
        let own = weapon::stem(&name).0;
        let about = known.as_ref().and_then(|known| known["weapons"].as_array()?.iter().find(|one| one["model"].as_str().is_some_and(|model| weapon::stem(model).0 == own)));
        let shared: Vec<(String, Vec<String>)> = about.and_then(|about| about["slots"].as_array()).into_iter().flatten().filter_map(|slot| {
            Some((slot["slot"].as_str()?.to_string(), slot["parts"].as_array()?.iter().filter_map(|part| Some(part.as_str()?.to_string())).collect()))
        }).collect();
        let files: Vec<String> = archive.entries.iter().map(|entry| self.ctx.name(entry)).collect();
        let slots: Vec<Value> = weapon::slots(&name, files.iter().map(String::as_str), &shared).into_iter().map(|(slot, parts)| json!({ "slot": slot, "parts": parts })).collect();
        Ok(serde_json::to_vec(&json!({ "slots": slots, "presets": about.map(|about| &about["presets"]), "known": known.is_some() }))?)
    }

    /// `q` is the request, which says what else should be in the file.
    fn glb(&self, ds: Vec<model::Drawable>, name: &str, source: Option<Source>, q: &Value) -> Result<Vec<u8>> {
        if q["obj"] == true {
            let own = name.rsplit('/').next().unwrap_or(name);
            let files = looks::obj(self.ctx, Some(self.game), own.rsplit_once('.').map_or(own, |parts| parts.0), ds, source);
            let list = serde_json::to_vec(&files.iter().map(|(name, bytes)| json!([name, bytes.len()])).collect::<Vec<_>>())?;
            return Ok([(list.len() as u32).to_le_bytes().to_vec(), list].into_iter().chain(files.into_iter().map(|file| file.1)).collect::<Vec<_>>().concat());
        }
        let words = self.words();
        let look = |h: u32| words.get(&h).cloned();
        let moves = q["moves"].as_array().into_iter().flatten().map(|one| {
            let (path, clip) = (one[0].as_str().context("a movement without a file")?, one[1].as_str().context("a movement without a name")?);
            scene::as_move(clip, &scene::motion(&self.read(path)?.0, clip, &self.beside(path))?)
        }).collect::<Result<Vec<_>>>()?;
        // whoever asks for all of it, or for a whole weapon, saves it for other programs
        let (all, shown) = (q["full"] == true, q["full"] != true && q["whole"] != true);
        looks::glb_with(self.ctx, Some(self.game), name.rsplit('/').next().unwrap_or(name), ds, &look, source, &model::Extras { all, shown, weld: false, moves: &moves })
    }

    /// Many models at their places in one file. One that cannot be read is left out, and the others still come.
    fn scene(&self, items: &[Value]) -> Result<Vec<u8>> {
        const MOST: usize = 600;
        let (mut models, mut known, mut placed) = (Vec::new(), HashMap::<&str, Option<usize>>::new(), Vec::new());
        for (number, item) in items.iter().enumerate() {
            let path = item["path"].as_str().context("a model without a path")?;
            let model = match known.get(path) {
                Some(known) => *known,
                None if models.len() >= MOST => bail!("there are more than {MOST} different models here: choose fewer things"),
                None => {
                    let (file, member) = part(path);
                    let read = self.read(&self.detailed(file)).and_then(|(contents, first, name)| {
                        let mut drawables = one(model::drawables(&contents, first)?, &contents, first, member)?;
                        model::whole(&mut drawables);
                        if drawables.len() > 1 { drawables.retain(|drawable| !model::is_stand_in_box(drawable)); }
                        if name.ends_with(&self.ctx.exe.platform.ext("ft")) { drawables.truncate(1); }
                        model::hang(&mut drawables);
                        looks::with_stores(self.ctx, self.game, |stores| surface::finish(self.ctx, self.game, &mut drawables, &contents, first, &name, None, stores));
                        Ok((looks::plain(name.rsplit_once('.').map_or(&name, |parts| parts.0)), drawables))
                    });
                    let model = read.inspect_err(|error| eprintln!("{path}: {error:#}")).ok().filter(|model| model.1.iter().any(|drawable| !drawable.geometries.is_empty()));
                    let place = model.map(|model| { models.push(model); models.len() - 1 });
                    eprintln!("progress {} {}", number + 1, items.len());
                    known.insert(path, place);
                    place
                }
            };
            let numbers = |key: &str, usual: &[f32]| -> Vec<f32> { usual.iter().enumerate().map(|(at, usual)| item[key][at].as_f64().map_or(*usual, |number| number as f32)).collect() };
            let (place, turn, scale) = (numbers("place", &[0.0; 3]), numbers("turn", &[0.0, 0.0, 0.0, 1.0]), numbers("scale", &[1.0; 2]));
            let Some(model) = model else { continue };
            let name = item["name"].as_str().map_or_else(|| models[model].0.clone(), str::to_string);
            placed.push(model::Placed { model, name, place: [place[0], place[1], place[2]], turn: [turn[0], turn[1], turn[2], turn[3]], scale: [scale[0], scale[1]] });
        }
        if placed.is_empty() { bail!("none of these models has a shape"); }
        looks::with_stores(self.ctx, self.game, |stores| {
            for (_, drawables) in &models { stores.ready(drawables); }
            model::scene(&models, &placed, &mut |texture| stores.png(texture))
        })
    }

    fn parts(&self, path: &str) -> Result<Vec<u8>> {
        let path = part(path).0;
        let (a, e) = self.entry(path)?;
        // the file's own size and place, and what is seen of it
        let shown = self.detailed(path);
        let (d, virt) = if shown == path { (a.read(&self.ctx.exe, &e)?, e.first as usize) } else { self.read(&shown).map(|x| (x.0, x.1))? };
        let ds = model::drawables(&d, virt)?;
        let names = model::shader_names(&d, virt).unwrap_or_default();
        let maps = model::shader_textures(&d, virt)?;
        let words = self.words();
        let word = |h: u32| words.get(&h).cloned().unwrap_or_else(|| format!("0x{h:08X}"));
        let (mut lo, mut hi, mut points, mut faces) = ([f32::MAX; 3], [f32::MIN; 3], 0, 0);
        for g in ds.iter().flat_map(|x| &x.geometries) {
            points += g.positions.len();
            faces += g.indices.len() / 3;
            for p in &g.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let mut textures = Vec::new();
        for (h, uses) in model::maps(&d, virt)? {
            let held = self.stores().describe(h);
            textures.push(json!({ "hash": format!("{h:016x}"), "name": self.ctx.names.get(h), "use": uses.into_iter().map(word).collect::<Vec<_>>(),
                "w": held.as_ref().map(|x| x.0), "h": held.as_ref().map(|x| x.1), "form": held.as_ref().map(|x| x.2.clone()), "levels": held.as_ref().map(|x| x.3),
                "file": held.as_ref().map(|x| x.4.strip_prefix(self.game).unwrap_or(&x.4).to_string_lossy().replace('\\', "/")), "bytes": held.as_ref().map(|x| x.5) }));
        }
        let materials: Vec<Value> = ds.iter().enumerate().flat_map(|(i, x)| {
            let (names, word, maps) = (&names, &word, &maps);
            x.diffuse.iter().enumerate().map(move |(k, t)| json!({ "shader": names.get(i).and_then(|n| n.get(k)).map(|h| word(*h)), "maps": maps.get(i).and_then(|n| n.get(k)).map(|m| m.iter().map(|x| (word(x.0), format!("{:016x}", x.1))).collect::<Vec<_>>()), "picture": t.filter(|t| *t != model::NO_TEXTURE).map(|t| format!("{t:016x}")),
                "faces": x.geometries.iter().filter(|g| g.shader == k).map(|g| g.indices.len() / 3).sum::<usize>() }))
        }).collect();
        Ok(serde_json::to_vec(&json!({ "shown": shown.rsplit('/').next().filter(|_| shown != path), "meshes": ds.iter().map(|x| x.geometries.len()).sum::<usize>(), "points": points, "faces": faces, "lo": lo, "hi": hi, "bones": ds.iter().map(|x| x.bones.len()).max(),
            "textures": textures, "materials": materials, "offset": e.at, "stored": e.stored, "size": e.size, "packed": !e.chunks.is_empty(), "encrypted": e.cipher.is_some(), "virtual": e.first }))?)
    }

    /// Words for the 32-bit numbers of shaders and their parameters, from the game's own program.
    fn words(&self) -> &HashMap<u32, String> {
        static WORDS: OnceLock<HashMap<u32, String>> = OnceLock::new();
        WORDS.get_or_init(|| {
            let mut all: HashMap<u32, String> = ["DiffuseTex", "BumpTex", "SpecularTex", "DetailTex", "NormalTex", "EmissiveTex", "AlbedoTex"].iter().map(|n| (hash::joaat(n), n.to_string())).collect();
            all.extend(self.ctx.words().unwrap_or_default());
            all
        })
    }
}

/// What a film in an archive is. Only its start is read, for films are as they are in an archive.
pub fn film(archive: &Archive, entry: &Entry) -> Result<Film> {
    let start = if entry.chunks.is_empty() && entry.cipher.is_none() {
        archive.source.bytes(archive.start + entry.at, entry.size.min(bink::START as u64) as usize)?.to_vec()
    } else {
        bail!("this film is packed, which no film of the game is")
    };
    Film::read(&start, entry.size)
}

/// `file#1a2b3c4d` is one model of a file that holds several: the file and the model's number.
fn part(path: &str) -> (&str, Option<u32>) {
    match path.rsplit_once('#').and_then(|(p, n)| u32::from_str_radix(n, 16).ok().map(|n| (p, n))) {
        Some((p, n)) => (p, Some(n)),
        None => (path, None),
    }
}

/// The native names of a table (`script.rs`) at `path`, read once a path; the ones of NYXARA_NATIVES without one.
fn natives_of(path: Option<&str>) -> Natives {
    static READ: OnceLock<Mutex<HashMap<String, Natives>>> = OnceLock::new();
    let Some(path) = path.filter(|p| !p.is_empty()) else { return Natives::usual().clone() };
    READ.get_or_init(Default::default).lock().unwrap().entry(path.to_string()).or_insert_with(|| Natives::load(path)).clone()
}

fn one(mut ds: Vec<model::Drawable>, d: &[u8], virt: usize, member: Option<u32>) -> Result<Vec<model::Drawable>> {
    let Some(m) = member else { return Ok(ds) };
    let i = model::members(d, virt).into_iter().find(|x| x.0 == m).filter(|x| x.1 < ds.len()).context("this file has no such model")?.1;
    Ok(vec![ds.swap_remove(i)])
}

/// `NXM1`, u32 parts, six f32 (the box), then for each part: u64 picture (0 for none), u32 points, u32 indices, the points
/// (3 f32), their directions (4 i8), their place on the picture (2 f32), the indices (u32). Parts with one picture are one.
fn mesh(ds: &[model::Drawable]) -> Result<Vec<u8>> {
    let mut groups: Vec<(u64, Vec<&model::Geometry>)> = Vec::new();
    for d in ds {
        let shown = |g: &model::Geometry| !g.indices.is_empty() && d.clear.get(g.shader) != Some(&model::drawn::UNSEEN);
        for g in d.geometries.iter().filter(|g| shown(g)) {
            let t = d.diffuse.get(g.shader).copied().flatten().filter(|t| *t != model::NO_TEXTURE).unwrap_or(0);
            match groups.iter_mut().find(|x| x.0 == t) {
                Some(x) => x.1.push(g),
                None => groups.push((t, vec![g])),
            }
        }
    }
    if groups.is_empty() {
        bail!("this model has no shape");
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut body = Vec::new();
    for (t, list) in &groups {
        let n: usize = list.iter().map(|g| g.positions.len()).sum();
        body.extend(t.to_le_bytes());
        body.extend((n as u32).to_le_bytes());
        body.extend((list.iter().map(|g| g.indices.len()).sum::<usize>() as u32).to_le_bytes());
        for p in list.iter().flat_map(|g| &g.positions) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
                body.extend(p[k].to_le_bytes());
            }
        }
        for g in list {
            let own;
            let normals = if g.normals.len() == g.positions.len() { &g.normals } else { own = smooth(g); &own };
            normals.iter().for_each(|v| body.extend([(v[0] * 127.0) as i8 as u8, (v[1] * 127.0) as i8 as u8, (v[2] * 127.0) as i8 as u8, 0]));
        }
        for g in list {
            for i in 0..g.positions.len() {
                let uv = g.uvs.as_ref().and_then(|u| u.get(i)).copied().unwrap_or_default();
                uv.iter().for_each(|v| body.extend(v.to_le_bytes()));
            }
        }
        let mut base = 0u32;
        for g in list {
            g.indices.iter().for_each(|i| body.extend((i + base).to_le_bytes()));
            base += g.positions.len() as u32;
        }
    }
    let mut out = b"NXM1".to_vec();
    out.extend((groups.len() as u32).to_le_bytes());
    lo.iter().chain(&hi).for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(body);
    Ok(out)
}

fn smooth(g: &model::Geometry) -> Vec<[f32; 3]> {
    let mut n = vec![[0f32; 3]; g.positions.len()];
    for t in g.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| g.positions.get(t[k] as usize).copied().unwrap_or_default());
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let f = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        for &i in t {
            if let Some(x) = n.get_mut(i as usize) {
                (0..3).for_each(|k| x[k] += f[k]);
            }
        }
    }
    n.iter_mut().for_each(|v| {
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        v.iter_mut().for_each(|x| *x /= l);
    });
    n
}

/// `NXS1`, u32 triangles, then nine f32 and a colour (4 u8) for each.
fn triangles(parts: &[shapes::Part]) -> Vec<u8> {
    let mut out = b"NXS1\0\0\0\0".to_vec();
    let mut n = 0u32;
    for p in parts {
        for t in p.indices.chunks_exact(3) {
            let Some([a, b, c]) = (|| Some([*p.positions.get(t[0] as usize)?, *p.positions.get(t[1] as usize)?, *p.positions.get(t[2] as usize)?]))() else { continue };
            [a, b, c].iter().flatten().for_each(|v| out.extend(v.to_le_bytes()));
            out.extend(p.colour);
            n += 1;
        }
    }
    out[4..8].copy_from_slice(&n.to_le_bytes());
    out
}

pub fn serve(ctx: &Ctx, game: &Path) -> Result<()> {
    let desk = Desk { ctx, game, stores: OnceLock::new(), open: Mutex::new(Vec::new()), racks: OnceLock::new(), bodies: OnceLock::new(), last_beside: Mutex::new(None) };
    let out = Mutex::new(std::io::stdout());
    let say = |head: Value, body: &[u8]| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{head}").and_then(|_| o.write_all(body)).and_then(|_| o.flush());
    };
    say(json!({ "ready": true }), &[]);
    rayon::scope(|s| {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let (desk, say) = (&desk, &say);
            s.spawn(move |_| {
                let q: Value = serde_json::from_str(&line).unwrap_or_default();
                let id = q["id"].clone();
                // a damaged file must not end the program that the window talks to
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| desk.answer(&q))).unwrap_or_else(|_| Err(nyxara_core::error::anyhow!("This file is damaged, or made in a way that is not known yet.")));
                match done {
                    Ok(b) => say(json!({ "id": id, "ok": true, "n": b.len() }), &b),
                    Err(e) => say(json!({ "id": id, "ok": false, "n": 0, "why": format!("{e:#}") }), &[]),
                }
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use nyxara_engine::serve::*;

    #[test]
    fn a_model_becomes_one_part_for_each_picture() {
        let g = |shader, n: u32| model::Geometry { positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, n as f32, 0.0]], uvs: None, normals: Vec::new(), indices: vec![0, 1, 2], shader, joints: Vec::new(), weights: Vec::new(), ..Default::default() };
        let d = model::Drawable { geometries: vec![g(0, 1), g(1, 2), g(0, 3)], diffuse: vec![Some(5), Some(model::NO_TEXTURE)], bump: Vec::new(), shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: Vec::new(), bones: Vec::new(), name: String::new(), ..Default::default() };
        let m = mesh(&[d]).unwrap();
        let u = |o: usize| u32::from_le_bytes(m[o..o + 4].try_into().unwrap());
        assert_eq!((&m[..4], u(4), f32::from_bits(u(24))), (&b"NXM1"[..], 2, 3.0));
        assert_eq!((u(32), u(40), u(44)), (5, 6, 6));
        let last = 48 + 6 * (12 + 4 + 8);
        assert_eq!((u(last + 12), u(last + 20)), (3, 5), "the second piece counts on from the first");
        assert_eq!(m[48 + 72 + 2] as i8, 127, "directions are made when the file has none");
    }
}
