//! The Tools tab of the RPF Manager: lists of the game for spreadsheets, natives and the scripts that call them, scripts as listings and
//! pseudocode, models, textures, the insides of a resource, the things a map file places, and mods made of loose files.

use image::imageops::FilterType;
use indexmap::{IndexMap, IndexSet};
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{files::once, saving::saved, App, Kinds};
use nyxara_manager::archives::{free, is_loose, is_store, Item, MANIFEST};
use nyxara_manager::engine::{rows, Failed};
use nyxara_manager::gamefiles::save_list;
use nyxara_manager::util::{human_size, natural, read_json, safe_name, safe_rel, write_json};
use nyxara_manager::{disk, pictures, util};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const CATALOG: [&str; 7] = ["vehicles", "weapons", "peds", "clothing", "vehicle_parts", "paints", "shop_items"];
const SHOWN: usize = 400;
/// Characters of a script that the window is given.
const SHOWN_TEXT: usize = 1_500_000;
const PICTURES: Kinds = &[("Pictures", &["png", "jpg", "jpeg", "bmp", "tga", "dds"])];
const LOOSE: &str = "(loose files of the game folder)";

/// Which natives each script calls, and how often. Read once for a game.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Natives {
    stamp: String,
    /// {script: [[native, calls]]}
    pub programs: IndexMap<String, Vec<(String, u64)>>,
    pub names: IndexMap<String, String>,
    table: String,
}

/// A change to one thing of a map file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Moved {
    i: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pos: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    heading: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reach: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scale: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    copy: Option<bool>,
    delete: Option<bool>,
}

type Table = (Vec<&'static str>, Vec<Vec<Value>>);

fn cell(value: &Value) -> String {
    match value { Value::Null => String::new(), Value::String(text) => text.clone(), other => other.to_string() }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map(|(stem, _)| stem).filter(|stem| !stem.is_empty()).unwrap_or(name)
}

/// Folders below `home` that fit a pattern of names, where `*` is any one folder.
fn below(home: &Path, pattern: &str) -> Vec<PathBuf> {
    pattern.split('/').fold(vec![home.to_path_buf()], |places, part| places.into_iter().flat_map(|place| {
        if part == "*" { disk::list(&place).unwrap_or_default().into_iter().filter(|path| path.is_dir()).collect() } else { Some(place.join(part)).filter(|path| path.is_dir()).into_iter().collect::<Vec<_>>() }
    }).collect())
}

fn numbers(path: &Path) -> Vec<u64> {
    pattern!(r"\d+").find_iter(&disk::name(path)).filter_map(|number| number.as_str().parse().ok()).collect()
}

impl App {
    /// The table of native names that best fits the game: the one of its build, or the newest. Mod loaders keep them below the game or
    /// in the data of the user.
    fn native_table(&self) -> String {
        let local = util::env_path("LOCALAPPDATA").map(|folder| folder.join("VODKA"));
        let homes = self.manager.game_folder().ok().into_iter().chain(local.iter().flat_map(|folder| [folder.clone(), folder.join("runtime")]));
        let mut found: Vec<PathBuf> = homes.flat_map(|home| ["vicemods/plugins/*/*/profiles", "vicemods/plugins/*/*/*/profiles", "profiles", "plugins/*/profiles"].into_iter().flat_map(move |places| below(&home, places)))
            .flat_map(|folder| disk::list(folder).unwrap_or_default())
            .filter(|file| { let name = disk::name(file).to_lowercase(); name.starts_with("natives") && name.ends_with(".json") && !name.contains("example") && file.is_file() }).collect();
        found.sort_by_key(|file| numbers(file));
        let build = self.manager.game_version();
        let fits = found.iter().rev().find(|file| !build.is_empty() && disk::name(file).contains(&build));
        fits.or(found.last()).map(|file| file.to_string_lossy().into_owned()).unwrap_or_default()
    }

    // ------------------------------------------------------------ lists for spreadsheets
    /// Lists of the game's vehicles, weapons, characters, clothes, vehicle parts, paints and shops, as CSV files or one JSON file.
    pub fn tool_catalog(self: &Arc<Self>, kinds: Vec<String>, form: Option<String>) -> Result<Value> {
        let form = form.unwrap_or_else(|| "csv".into());
        if !["csv", "json"].contains(&form.as_str()) {
            bail!("Choose CSV or JSON.");
        }
        let wanted: Vec<&str> = CATALOG.into_iter().filter(|kind| kinds.is_empty() || kinds.iter().any(|one| one == kind)).collect();
        let Some(folder) = self.host.folder("Where should the catalog go?") else { return Ok(Value::Null) };
        let tables = wanted.into_iter().map(|kind| Ok((kind, self.catalog_table(kind)?))).collect::<Result<Vec<(&str, Table)>>>()?;
        let mut files = Vec::new();
        if form == "json" {
            let mut all = Map::from_iter([("game".to_string(), json!(self.manager.game_version())), ("made".into(), json!(util::now("%Y-%m-%d %H:%M")))]);
            for (kind, (heads, rows)) in &tables {
                all.insert(kind.to_string(), rows.iter().map(|row| heads.iter().map(|head| head.to_string()).zip(row.iter().cloned()).collect::<Value>()).collect());
            }
            let target = free(folder.join("nyxara_catalog.json"));
            disk::write(&target, serde_json::to_vec_pretty(&all)?)?;
            files.push(target);
        } else {
            for (kind, (heads, rows)) in &tables {
                let target = free(folder.join(format!("{kind}.csv")));
                save_list(&target, heads, rows.iter().map(|row| row.iter().map(cell).collect()))?;
                files.push(target);
            }
        }
        let mut result = saved(&files, &folder);
        result["rows"] = tables.iter().map(|(kind, (_, rows))| (kind.to_string(), json!(rows.len()))).collect();
        Ok(result)
    }

    fn catalog_table(&self, kind: &str) -> Result<Table> {
        let mm = &self.manager;
        Ok(match kind {
            "vehicles" => (vec!["Name", "Class", "Model", "Size", "Place"], self.listed_rows(kind)?.iter().map(|one| vec![json!(one.shown()), json!(one.group), json!(one.name), json!(one.size), json!(one.path)]).collect()),
            "weapons" => (vec!["Model", "Class", "Parts", "Size", "Place"], self.listed_rows(kind)?.iter().filter(|one| one.known).map(|one| vec![json!(one.name), json!(one.group), json!(one.parts), json!(one.size), json!(one.path)]).collect()),
            "peds" => (vec!["Id", "Name", "Group", "Looks"], mm.people()?.into_iter().map(|one| vec![json!(one.id), json!(one.n), json!(one.g), json!(one.looks)]).collect()),
            "clothing" => (vec!["Garment", "Slot", "Cut", "Place"], mm.garments()?.into_iter().map(|(path, name, slot, cut)| vec![json!(name), json!(slot), json!(cut), json!(path)]).collect()),
            "vehicle_parts" => (vec!["Part", "Group", "Size", "Place"], mm.files_of("vehicles")?.iter().filter(|one| one.folder.contains("vehicles_mods") || one.name.to_lowercase().contains("_mod_"))
                .map(|one| vec![json!(one.name), json!(one.folder.rsplit('/').next()), json!(one.size), json!(one.path)]).collect()),
            "paints" => {
                let mut names: Vec<String> = self.listed_rows("vehicles")?.iter().map(|one| pattern!(r"_(hi|mid)$").replace(stem(one.shown()), "").into_owned()).collect::<IndexSet<_>>().into_iter().collect();
                names.sort_by_cached_key(|name| natural(name));
                let mut painted: Vec<Vec<Value>> = Vec::new();
                for some in names.chunks(400) {
                    let said: Vec<Vec<Value>> = serde_json::from_value(mm.ask_json("paints", json!({"names": some}))?)?;
                    painted.extend(said.into_iter().filter(|row| row.get(1).is_some_and(|colour| !colour.is_null() && *colour != "")));
                }
                (vec!["Vehicle", "Colour", "Alpha"], painted)
            }
            _ => (vec!["Shop file", "Place"], mm.names_like("%", "%shop%.zmt")?.into_iter().map(|(folder, name)| vec![json!(name), json!(folder)]).collect()),
        })
    }

    // ------------------------------------------------------------ natives and scripts
    fn scripts(&self) -> Result<Vec<Item>> {
        let mut rows = self.manager.files_of("scripts")?;
        rows.sort_by_cached_key(|one| (!one.known, natural(&one.name)));
        Ok(rows)
    }

    /// Read once for a game (`natives.json`), and again after an update.
    pub(super) fn native_index(&self) -> Result<Natives> {
        let (scripts, table, file) = (self.scripts()?, self.native_table(), self.manager.paths.root.join("natives.json"));
        let changed = disk::about(&table).map_or(0, |about| disk::changed(&about));
        let stamp = json!([scripts.iter().map(|one| json!([one.path, one.size, one.hash])).collect::<Vec<_>>(), table, changed]);
        let stamp = util::sha256(serde_json::to_vec(&stamp)?);
        if let Some(kept) = read_json::<Natives>(&file).filter(|kept| kept.stamp == stamp) {
            return Ok(kept);
        }
        #[derive(Deserialize)]
        struct Said { names: IndexMap<String, String>, programs: Vec<(String, Option<Vec<(String, u64)>>)> }
        let mut known = Natives { stamp, table, ..Natives::default() };
        for some in scripts.chunks(100) {
            let paths: Vec<&String> = some.iter().map(|one| &one.path).collect();
            let said: Said = serde_json::from_value(self.manager.ask_json("native_calls", json!({"paths": paths, "natives": known.table}))?)?;
            known.names.extend(said.names);
            known.programs.extend(said.programs.into_iter().filter_map(|(path, calls)| Some((path, calls?))));
        }
        write_json(file, &known)?;
        Ok(known)
    }

    /// Every native that the game's scripts call: address, name, scripts and calls.
    pub fn tool_natives(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        let (index, words) = (self.native_index()?, words.unwrap_or_default().trim().to_lowercase());
        let mut totals: IndexMap<&str, (u64, u64)> = IndexMap::new();
        for (native, calls) in index.programs.values().flatten() {
            let total = totals.entry(native).or_default();
            (total.0, total.1) = (total.0 + 1, total.1 + calls);
        }
        let name = |native: &str| index.names.get(native).map_or("", String::as_str);
        let mut found: Vec<(&str, &str, u64, u64)> = totals.iter().map(|(native, (scripts, calls))| (*native, name(native), *scripts, *calls)).filter(|(native, name, ..)| native.contains(&words) || name.to_lowercase().contains(&words)).collect();
        found.sort_by_cached_key(|(native, name, ..)| (name.is_empty(), natural(if name.is_empty() { native } else { name })));
        Ok(json!({"rows": found.iter().take(3000).collect::<Vec<_>>(), "n": found.len(), "all": totals.len(), "scripts": index.programs.len(), "table": if index.table.is_empty() { String::new() } else { disk::name(&index.table) }}))
    }

    /// The scripts that call one native: path, name, calls.
    pub fn tool_native(self: &Arc<Self>, native: String) -> Result<Value> {
        if !pattern!(r"^[0-9a-f]{1,16}$").is_match(&native) {
            bail!("That is not a native's address.");
        }
        let index = self.native_index()?;
        let mut found: Vec<(&String, &str, u64)> = index.programs.iter().flat_map(|(path, used)| used.iter().filter(|(one, _)| *one == native).map(move |(_, calls)| (path, path.rsplit('/').next().unwrap_or(""), *calls))).collect();
        found.sort_by_cached_key(|(_, name, calls)| (std::cmp::Reverse(*calls), natural(name)));
        for (path, ..) in &found { self.remember(path)?; }
        Ok(json!(found))
    }

    /// An entry found by its whole path, kept so that the window can open it.
    fn remember(&self, path: &str) -> Result<Item> {
        if let Ok(item) = self.item(path) {
            return Ok(item);
        }
        let item = self.manager.file_at(path)?.ok_or_else(|| anyhow!("That file is not in the game any more. Read the game again."))?;
        self.files.items.lock().insert(path.into(), item.clone());
        Ok(item)
    }

    pub fn tool_scripts(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        let (words, mut found) = (words.unwrap_or_default().trim().to_lowercase(), self.scripts()?);
        found.retain(|one| one.path.to_lowercase().contains(&words));
        Ok(json!({"rows": self.keep(found.iter().take(3000)), "n": found.len()}))
    }

    /// A script as its listing and as pseudocode, with the natives it calls. The window gets the first 1.5 million characters of each (a
    /// long mission runs to several); saving writes them whole.
    pub fn tool_script(self: &Arc<Self>, path: String, whole: Option<bool>) -> Result<Value> {
        let item = self.remember(&path)?;
        let mut said = self.manager.ask_json("script", json!({"path": item.path, "natives": self.native_table()}))?;
        if let Some(calls) = said["calls"].as_array_mut() {
            calls.sort_by_cached_key(|row| { let (native, name) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or("")); (name.is_empty(), natural(if name.is_empty() { native } else { name })) });
        }
        let mut cut = false;
        for key in ["asm", "code"].into_iter().filter(|_| !whole.unwrap_or(false)) {
            if let Some((end, _)) = said[key].as_str().and_then(|text| text.char_indices().nth(SHOWN_TEXT)) {
                said[key] = format!("{}\n\n// … the rest is in the saved file (Save)", &said[key].as_str().unwrap_or("")[..end]).into();
                cut = true;
            }
        }
        said["cut"] = cut.into();
        Ok(said)
    }

    pub fn tool_save_script(self: &Arc<Self>, path: String) -> Result<Value> {
        let item = self.remember(&path)?;
        let Some(folder) = self.host.folder("Where should the script go?") else { return Ok(Value::Null) };
        let said = self.tool_script(path, Some(true))?;
        let files = [(".asm", "asm"), (".pseudo.txt", "code")].into_iter().map(|(ending, key)| {
            let target = free(folder.join(format!("{}{ending}", safe_name(stem(&item.name)))));
            disk::write(&target, said[key].as_str().unwrap_or(""))?;
            Ok(target)
        }).collect::<Result<Vec<_>>>()?;
        Ok(saved(&files, &folder))
    }

    // ------------------------------------------------------------ finding files
    fn search(&self, words: Option<String>, kind: &str, most: usize) -> Result<Value> {
        let words = words.unwrap_or_default().trim().to_string();
        if words.chars().count() < 2 {
            return Ok(json!({"rows": [], "n": 0}));
        }
        let mut found = self.manager.find_files(format!("{words} {kind}").trim(), "", most)?;
        if kind == "type:texture" { found.retain(|one| one.kind == "texture"); }
        let found = once(found);
        Ok(json!({"rows": self.keep(found.iter().take(SHOWN)), "n": found.len()}))
    }

    /// Models of every kind (vehicles, weapons, characters, props, the map) whose name has the words.
    pub fn tool_models(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        self.search(words, "type:model", 3000)
    }

    pub fn tool_textures(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        self.search(words, "type:texture", 5000)
    }

    pub fn tool_find(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        self.search(words, "", 3000)
    }

    pub fn tool_map_files(self: &Arc<Self>, words: Option<String>) -> Result<Value> {
        self.search(words, "type:zmap", 5000)
    }

    // ------------------------------------------------------------ textures
    /// One texture: its size, form, levels and store, and a picture of it for the window.
    pub fn tool_texture(self: &Arc<Self>, path: String) -> Result<Value> {
        let hash = self.remember(&path)?.hash;
        let mut info = self.manager.ask_json("texinfo", json!({"hash": hash}))?;
        let target = self.manager.paths.tmp().join("textures").join(format!("{hash}.view.png"));
        if !target.is_file() {
            let data = self.manager.ask_engine("save", json!({"hash": hash, "kind": "png"}))?;
            pictures::shrink(&data, &target, 1024).or_else(|_| disk::write_in(&target, &data))?;
        }
        self.show(format!("t{hash}"), vec![target]);
        info["src"] = format!("view/t{hash}/0").into();
        info["z"] = human_size(info["bytes"].as_f64().unwrap_or(0.0)).into();
        info["path"] = path.into();
        Ok(info)
    }

    /// Use a picture of the user's own for a texture: brought to the texture's size, then put in the mod being made, which writes it in
    /// the texture's own form when it is installed.
    pub fn tool_texture_replace(self: &Arc<Self>, path: String) -> Result<Value> {
        let item = self.remember(&path)?;
        let info = self.manager.ask_json("texinfo", json!({"hash": item.hash}))?;
        let Some(source) = self.host.files(&format!("Choose the picture for {}", item.name), PICTURES, false).pop() else { return Ok(Value::Null) };
        let holder = disk::Box::new(&self.manager.paths.tmp(), "tmp")?;
        let mut ready = source.clone();
        if disk::ending(&source) != ".dds" {
            let side = |key: &str| info[key].as_u64().filter(|side| (1..=16384).contains(side)).map(|side| side as u32).ok_or_else(|| anyhow!("The size of this texture is not known."));
            let (wide, high, mut picture) = (side("w")?, side("h")?, pictures::open(&disk::read(&source)?)?);
            if (picture.width(), picture.height()) != (wide, high) { picture = picture.resize_exact(wide, high, FilterType::CatmullRom); }
            ready = holder.join(format!("{}.png", safe_name(&item.name)));
            pictures::save(&picture.to_rgba8().into(), &ready)?;
        }
        Ok(json!({"place": self.manager.replace_file(&item, &ready)?, "w": info["w"], "h": info["h"]}))
    }

    // ------------------------------------------------------------ the insides of a resource, and map files
    pub fn tool_inspect(self: &Arc<Self>, path: String) -> Result<Value> {
        let item = self.remember(&path)?;
        if item.is_archive() || is_loose(&item.path) && !is_store(&item.path) {
            bail!("Choose a file inside an archive.");
        }
        let mut said = self.manager.ask_json("inspect", json!({"path": item.path, "natives": self.native_table()}))?;
        said["sizes"] = ["size", "stored", "virtual", "physical"].into_iter().map(|key| (key.to_string(), json!(human_size(said[key].as_f64().unwrap_or(0.0))))).collect();
        Ok(said)
    }

    /// The things a map file places: number, model number, model, place, rotation, scale, how far it is drawn, and whether it can be
    /// changed.
    pub fn tool_things(self: &Arc<Self>, path: String) -> Result<Value> {
        let said: Vec<Vec<Value>> = serde_json::from_value(self.manager.ask_json("things", json!({"path": self.remember(&path)?.path}))?)?;
        Ok(said.into_iter().enumerate().map(|(at, row)| std::iter::once(json!(at)).chain(row).collect::<Value>()).collect())
    }

    /// The changes to a map file, put in the mod being made as the file's XML. It is installed like any archive mod.
    pub fn tool_map_save(self: &Arc<Self>, path: String, changes: Vec<Moved>) -> Result<Value> {
        let item = self.remember(&path)?;
        if changes.is_empty() {
            bail!("Nothing has been changed yet.");
        }
        let clean: Vec<Moved> = changes.into_iter().take(5000).map(|mut one| {
            if let Some(pos) = &mut one.pos { pos.truncate(3); }
            if let Some(scale) = &mut one.scale { scale.truncate(2); }
            one.model = one.model.filter(|model| !model.is_empty()).map(|model| model.chars().take(120).collect());
            (one.copy, one.delete) = (Some(one.copy == Some(true)), Some(one.delete == Some(true)));
            one
        }).collect();
        let xml = self.manager.ask_engine("map_edit", json!({"path": item.path, "changes": clean}))?;
        let place = safe_rel(&item.path)? + ".xml";
        self.manager.archives.put(&place, |target| disk::write_in(target, &xml))?;
        Ok(json!({"place": place, "n": clean.len()}))
    }

    // ------------------------------------------------------------ mods made of loose files
    /// A copy of the user's folder, which itself stays as it is: a check writes a manifest.
    fn copied(&self, folder: &str) -> Result<(PathBuf, disk::Box, PathBuf)> {
        let root = PathBuf::from(folder);
        if !root.is_dir() {
            bail!("That folder is not there any more.");
        }
        let holder = disk::Box::new(&self.manager.paths.tmp(), "tmp")?;
        let copy = holder.join("mod");
        disk::copy_tree(&root, &copy)?;
        Ok((root, holder, copy))
    }

    /// A folder of loose files laid out like the game: what goes into which archive, and which nested archives are built again (only
    /// those that files go into; the others stay as they are).
    pub fn tool_pack_check(self: &Arc<Self>, folder: Option<String>) -> Result<Value> {
        let folder = match folder.filter(|folder| !folder.is_empty()) {
            Some(folder) => folder,
            None => match self.host.folder("Choose the folder with the mod's files") { Some(folder) => folder.to_string_lossy().into_owned(), None => return Ok(Value::Null) },
        };
        let (root, _holder, copy) = self.copied(&folder)?;
        let files: Vec<PathBuf> = disk::walk(&root).into_iter().filter(|file| disk::name(file) != MANIFEST).collect();
        if files.is_empty() {
            bail!("That folder has no files.");
        }
        let places: Vec<String> = files.iter().map(|file| disk::below(file, &root)).collect();
        let (outer, nested) = archives_of(&places);
        let mm = &self.manager;
        let checked = mm.describe_archive_mod(&copy, &disk::name(&root), "1.0", "").and_then(|_| mm.check_archive_mod(&copy));
        let report = checked.or_else(|error| match error.downcast_ref::<Failed>() {
            Some(failed) => Ok(rows(&failed.output).pop().unwrap_or_else(|| json!({"errors": [failed.why], "warnings": []}))),
            None => Err(error),
        })?;
        let list = |key: &str| report[key].as_array().into_iter().flatten().take(200).cloned().collect::<Vec<_>>();
        Ok(json!({"folder": root, "files": files.len(), "size": human_size(files.iter().filter_map(|file| disk::size(file).ok()).sum::<u64>() as f64), "archives": outer, "nested": nested, "errors": list("errors"), "warnings": list("warnings")}))
    }

    pub fn tool_pack_install(self: &Arc<Self>, folder: String, name: String) -> Result<Vec<String>> {
        self.game_is_closed()?;
        let (root, _holder, copy) = self.copied(&folder)?;
        let name = if name.trim().is_empty() { disk::name(root) } else { name.trim().into() };
        let _only = self.manager.alone();
        self.manager.install_archive_folder(&copy, &name, "1.0", &self.chosen("who"))
    }

    /// The folder as a finished archive mod (.zip with its manifest) for others to install.
    pub fn tool_pack_zip(self: &Arc<Self>, folder: String, name: String) -> Result<Value> {
        let (root, holder, copy) = self.copied(&folder)?;
        let name = if name.trim().is_empty() { disk::name(root) } else { name.trim().to_string() };
        let Some(target) = self.host.save("Save the mod", &format!("{}.zip", safe_name(&name)), &[("Zip archive", &["zip"])]) else { return Ok(Value::Null) };
        self.manager.describe_archive_mod(&copy, &name, "1.0", &self.chosen("who"))?;
        let made = holder.join("out.zip");
        nyxara_manager::ingestion::pack(&copy, &made)?;
        disk::remove(&target)?;                          // the dialog has asked whether it may be replaced
        disk::shift(&made, &target)?;
        Ok(saved(&[target.clone()], target.parent().unwrap_or(&target)))
    }
}

/// The archives that these files go into, with how many go into each; and the archives inside those.
fn archives_of(places: &[String]) -> (Vec<(String, usize)>, Vec<(String, usize)>) {
    let (mut outer, mut nested) = (BTreeMap::new(), BTreeMap::new());
    let holds = |part: &str| part.to_lowercase().ends_with(".rpf");
    for place in places {
        let parts: Vec<&str> = place.split('/').collect();
        let Some(top) = parts.iter().position(|part| holds(part) || is_store(part)) else { *outer.entry(LOOSE.to_string()).or_default() += 1; continue };
        *outer.entry(parts[..=top].join("/")).or_default() += 1;
        for at in (top + 1..parts.len().saturating_sub(1)).filter(|&at| holds(parts[at])) { *nested.entry(parts[..=at].join("/")).or_default() += 1; }
    }
    [outer, nested].map(|all| { let mut all: Vec<(String, usize)> = all.into_iter().collect(); all.sort_by_cached_key(|(name, _)| natural(name)); all }).into()
}

#[cfg(test)]
mod tests {
    use nyxara_manager::app::tools::*;

    #[test]
    fn files_are_counted_by_archive() {
        let places = ["a.rpf/x.zdr", "a.rpf/in/b.rpf/y.zdr", "a.rpf/in/b.rpf/z.zdr", "tex.ttpf/t.png", "readme.txt"].map(String::from);
        let (outer, nested) = archives_of(&places);
        assert_eq!(outer, [(LOOSE.to_string(), 1), ("a.rpf".into(), 3), ("tex.ttpf".into(), 1)]);
        assert_eq!(nested, [("a.rpf/in/b.rpf".to_string(), 2)]);
    }

    #[test]
    fn places_are_found_by_pattern() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-below").unwrap();
        disk::write_in(holder.join("plugins/one/profiles/natives.1.json"), b"{}").unwrap();
        disk::write_in(holder.join("plugins/two/other/x"), b"").unwrap();
        assert_eq!(below(&holder, "plugins/*/profiles"), [holder.join("plugins").join("one").join("profiles")]);
        assert!(numbers(Path::new("natives.1.10.json")) > numbers(Path::new("natives.1.9.json")));
    }
}
