//! The RPF Manager: the game's own files and archives, their lists, and the mod that is made of them.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{App, ANY_FILE};
use nyxara_manager::archives::{is_loose, is_store, Item, PREVIEW_LIMIT};
use nyxara_manager::downloads::Cancelled;
use nyxara_manager::gamefiles::{has_list, save_list, type_name, without_detail};
use nyxara_manager::util::{human_size, natural, thousands};
use nyxara_manager::{disk, pictures};
use parking_lot::Mutex;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Rows that are sent at once; more follow on request.
const ROWS: usize = 400;
const MOST_ROWS: usize = 20_000;
/// Rows that can be opened later. The oldest are forgotten.
const REMEMBERED: usize = 60_000;
const BYTES: usize = 4096;
/// Models that the engine draws the way the game does.
pub(super) const MODELS: [&str; 3] = ["zdr", "zdd", "zft"];
/// What may stand in an address as it is.
const ADDRESS: &AsciiSet = &NON_ALPHANUMERIC.remove(b'/').remove(b'_').remove(b'.').remove(b'-').remove(b'~');

struct Listing {
    rows: Vec<Item>,
    groups: Vec<(String, usize)>,
}

#[derive(Default)]
pub(super) struct Files {
    /// What the window was told about, by path. Only files that were listed can be opened later.
    pub items: Mutex<IndexMap<String, Item>>,
    listed: Mutex<HashMap<String, Arc<Listing>>>,
    /// The files behind the previews that the page shows.
    pub shown: Mutex<IndexMap<String, Vec<PathBuf>>>,
    reading: AtomicBool,
    stop: AtomicBool,
    /// The game whose reading was stopped: it does not start again by itself.
    stopped_at: Mutex<String>,
    viewing: Mutex<()>,
    /// Films that are being recorded.
    pub films: Mutex<Vec<(u64, PathBuf)>>,
}

fn icon(item: &Item) -> &'static str {
    let ending = if item.kind.is_empty() { item.name.rsplit('.').next().unwrap_or("") } else { &item.kind }.to_lowercase();
    match ending.as_str() {
        _ if item.is_archive() || is_store(&item.name) => "rp",
        "ztd" | "texture" | "png" | "jpg" | "dds" | "ico" => "tx",
        "exe" | "dll" | "xml" | "txt" | "ini" | "json" | "meta" => "fi",
        _ => "bi",
    }
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// What a video of the game is, in words. Nyxara has no player for them.
fn film_words(film: &Value) -> String {
    let number = |key: &str| film[key].as_u64().unwrap_or(0);
    let seconds = film["seconds"].as_f64().unwrap_or(0.0).round() as u64;
    let mut lines = vec![
        format!("Bink 2 video ({})", film["sort"].as_str().unwrap_or("")), format!("{} x {}, {}:{:02} long", number("width"), number("height"), seconds / 60, seconds % 60),
        format!("{} pictures, {} a second", thousands(number("frames") as i64), (film["fps"].as_f64().unwrap_or(0.0) * 1000.0).round() / 1000.0),
    ];
    for track in film["tracks"].as_array().into_iter().flatten() {
        let (rate, two) = (track["rate"].as_u64().unwrap_or(0), track["channels"] == 2);
        lines.push(format!("Sound track {}: {} Hz, {}", track["number"], thousands(rate as i64), if two { "stereo" } else { "mono" }));
    }
    if film["complete"] != true { lines.push("The file is not complete.".into()); }
    lines.extend([String::new(), "Save raw keeps the video as it is, for a Bink player.".into()]);
    lines.join("\n")
}

impl App {
    /// Short rows for the page, which can open these files from now on.
    pub(super) fn keep<'a>(&self, rows: impl IntoIterator<Item = &'a Item>) -> Vec<Value> {
        let mut items = self.files.items.lock();
        let rows = rows.into_iter().map(|item| {
            items.insert(item.path.clone(), item.clone());
            json!({
                "path": item.path, "n": item.name, "t": type_name(&item.kind, &item.name), "s": human_size(item.size as f64), "b": item.size,
                "o": item.offset.map(|at| format!("0x{at:010X}")).unwrap_or_default(), "i": icon(item), "h": item.hash, "g": item.group, "title": item.title,
                "in": folder_of(&item.path), "known": item.known, "parts": item.parts,
            })
        }).collect();
        let more = items.len().saturating_sub(REMEMBERED);
        if more > 0 { items.drain(..more); }
        rows
    }

    pub(super) fn item(&self, path: &str) -> Result<Item> {
        self.files.items.lock().get(path).cloned().ok_or_else(|| anyhow!("Open the folder of that file again."))
    }

    // ------------------------------------------------------------ reading the game once
    pub fn rpf_info(self: &Arc<Self>) -> Result<Value> {
        let (mm, reading) = (&self.manager, self.files.reading.load(Ordering::Relaxed));
        if !mm.game_ready() {
            return Ok(json!({"game": false, "ready": false, "reading": reading, "root": ""}));
        }
        let game = mm.settings().game_dir.clone();
        let (done, name) = (mm.index_ready(), Some(disk::name(&game)).filter(|name| !name.is_empty()).unwrap_or(game.clone()));
        let some = done || mm.index_begun();
        let mut result = json!({"game": true, "tool": true, "ready": done, "some": some, "reading": reading, "root": name, "version": mm.game_version(), "old": 0, "sum": {},
                                "mods": self.archive_mod_rows(), "world": mm.world_ready(), "stopped": *self.files.stopped_at.lock() == game});
        if some {
            let total = mm.index_summary()?;
            result["sum"] = json!({"archives": total.archives, "files": total.files, "names": total.names, "texts": total.texts, "unread": total.unread, "why": total.why});
            if done { result["old"] = mm.index_outdated()?.len().into(); }
        }
        Ok(result)
    }

    /// Read every archive, once, then the map. Progress goes to the page as it comes; `first` is the list that is open.
    pub fn rpf_read(self: &Arc<Self>, again: Option<bool>, first: Option<String>) -> Result<bool> {
        self.manager.look_at(first.as_deref().unwrap_or(""));
        if self.files.reading.swap(true, Ordering::AcqRel) {        // two requests can come at the same moment
            return Ok(false);
        }
        self.files.stop.store(false, Ordering::Relaxed);
        self.files.stopped_at.lock().clear();
        let app = self.clone();
        std::thread::spawn(move || {
            let read = app.read_game(again.unwrap_or(false));
            let stopped = app.files.stop.load(Ordering::Relaxed);
            app.files.reading.store(false, Ordering::Release);
            app.files.listed.lock().clear();
            if stopped { *app.files.stopped_at.lock() = app.manager.settings().game_dir.clone(); }
            let error = read.err().filter(|error| !error.is::<Cancelled>() && !stopped && !app.is_closing()).map(|error| error.to_string()).unwrap_or_default();
            if !error.is_empty() { app.manager.error(&error); }
            app.tell("reading", json!({"on": false, "t": error, "stopped": stopped, "info": app.rpf_info().unwrap_or_default()}));
        });
        Ok(true)
    }

    fn read_game(self: &Arc<Self>, again: bool) -> Result<()> {
        let (mm, stage, last) = (&self.manager, Mutex::new("read"), Mutex::new((None::<Instant>, String::new())));
        let tell = |text: &str, share: f64| {
            let (mut last, start) = (last.lock(), text.split(':').next().unwrap_or(""));
            // the engine can say more in a second than anyone can read
            if last.0.is_none_or(|then| then.elapsed() > Duration::from_millis(150)) || start != last.1 {
                *last = (Some(Instant::now()), start.into());
                self.tell("reading", json!({"on": true, "t": text, "p": (share.max(0.0) * 1000.0).round() / 10.0, "open": share < 0.0, "do": *stage.lock()}));
            }
        };
        let stopped = || self.files.stop.load(Ordering::Relaxed) || self.is_closing();
        let map = |again: bool| -> Result<()> {
            self.files.listed.lock().clear();
            if !again && mm.world_ready() { return Ok(()); }
            *stage.lock() = "map";
            self.tell("reading", json!({"on": true, "t": "Building the map", "p": 0, "open": true, "do": "map", "info": self.rpf_info()?}));
            match mm.build_world(&tell, &stopped) {
                Err(error) if !error.is::<Cancelled>() => mm.warn(&format!("The map could not be built: {error}")),
                built => { built?; }
            }
            Ok(())
        };
        mm.update_index(&tell, &stopped, again)?;
        map(again)?;
        if !mm.has_names() {                             // no internet: the names come out of the game itself, after everything else
            *stage.lock() = "names";
            mm.build_names(&tell, &stopped)?;
            *stage.lock() = "read";
            mm.update_index(&tell, &stopped, false)?;
            map(false)?;
        }
        // what is inside the files has names too; everything can be looked at without them
        if nyxara_manager::app::collecting::words_outdated(&mm.archives.names, &mm.game_version()) {
            *stage.lock() = "names";
            match mm.build_words(&tell, &stopped) {
                Err(error) if !error.is::<Cancelled>() => mm.warn(&format!("The names inside the game's files could not be looked for: {error}")),
                built => built?,
            }
        }
        Ok(())
    }

    /// The user opened another list while the game is being read: what it needs comes next.
    pub fn rpf_first(self: &Arc<Self>, which: String) -> Result<()> {
        self.manager.look_at(&which);
        Ok(())
    }

    pub fn rpf_stop(self: &Arc<Self>) -> Result<()> {
        self.files.stop.store(true, Ordering::Relaxed);
        Ok(())
    }

    // ------------------------------------------------------------ lists
    /// Folders and archives in the game folder, with their sizes.
    pub fn rpf_tree(self: &Arc<Self>) -> Result<Value> {
        let files = self.manager.loose_files()?;
        Ok(files.iter().map(|(item, _)| item).filter(|item| item.is_archive() || is_store(&item.name)).take(5000).map(|item| json!([item.name, human_size(item.size as f64)])).collect())
    }

    /// One place in the game: its folders, and its files by type. With words, all files below it that fit.
    pub fn rpf_folder(self: &Arc<Self>, archive: String, inside: String, words: Option<String>, start: Option<usize>) -> Result<Value> {
        let mm = &self.manager;
        if !archive.is_empty() && !is_loose(&archive) && !self.files.items.lock().contains_key(&archive) && mm.file_at(&archive)?.is_none() {
            bail!("Open the folder of that archive again.");       // neither listed before nor known from reading the game
        }
        let words = words.unwrap_or_default().trim().to_string();
        let below = [archive.as_str(), &inside].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/");
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        if !words.is_empty() && !below.is_empty() && mm.index_begun() {
            files = mm.find_files(&words, &below, 3000)?;
        } else {
            (folders, files) = { let found = mm.archive_folder(&archive, &inside)?; files.extend(found.1); (found.0, files) };
            if !words.is_empty() {
                let small = words.to_lowercase();
                folders.retain(|name| name.to_lowercase().contains(&small));
                files.retain(|item| item.name.to_lowercase().contains(&small));
                if mm.index_begun() { files.extend(mm.find_files(&words, "", 3000)?); }       // the whole game
            }
        }
        let mut groups: BTreeMap<(bool, String), Vec<&Item>> = BTreeMap::new();
        for item in &files {
            let name = type_name(&item.kind, &item.name);
            groups.entry((name != "Rage Package File", name)).or_default().push(item);
        }
        let most = ROWS + start.unwrap_or(0);
        Ok(json!({"folders": folders, "n": files.len() + folders.len(),
                  "groups": groups.into_iter().map(|((_, name), rows)| json!({"t": name, "n": rows.len(), "rows": self.keep(rows.into_iter().take(most))})).collect::<Vec<_>>()}))
    }

    fn listing(&self, key: &str) -> Result<Arc<Listing>> {
        if !has_list(key) {
            bail!("There is no list called {key}.");
        }
        if let Some(kept) = self.files.listed.lock().get(key) {
            return Ok(kept.clone());
        }
        let mut rows = self.manager.files_of(key)?;
        if key == "weapons" {
            // a weapon's parts carry its name and more
            let names: Vec<String> = rows.iter().map(|item| without_detail(item.name.rsplit_once('.').map_or(item.name.as_str(), |(stem, _)| stem)).to_lowercase()).collect();
            let mut sorted = names.clone();
            sorted.sort_unstable();
            for (item, name) in rows.iter_mut().zip(&names).filter(|(item, _)| item.known) {
                let start = format!("{name}_");
                let from = sorted.partition_point(|other| *other < start);
                item.parts = sorted[from..].iter().take_while(|other| other.starts_with(&start)).count();
            }
        }
        let mut groups: Vec<(String, usize)> = nyxara_manager::archives::counted(rows.iter().map(|item| item.group.as_str())).into_iter().map(|(name, count)| (name.to_string(), count)).collect();
        groups.sort_by_cached_key(|(name, _)| natural(name));
        let listing = Arc::new(Listing { rows, groups });
        self.files.listed.lock().insert(key.into(), listing.clone());
        Ok(listing)
    }

    /// The rows of a list, for the tools.
    pub(super) fn listed_rows(&self, key: &str) -> Result<Vec<Item>> {
        Ok(self.listing(key)?.rows.clone())
    }

    /// A list of one kind of file, from everything that was read.
    pub fn rpf_list(self: &Arc<Self>, key: String, words: Option<String>, group: Option<String>, count: Option<usize>) -> Result<Value> {
        let (list, words, group) = (self.listing(&key)?, words.unwrap_or_default().trim().to_lowercase(), group.unwrap_or_default());
        let fits = |item: &&Item| (group.is_empty() || item.group == group) && (words.is_empty() || [&item.name, &item.hash, &item.group].iter().any(|text| text.to_lowercase().contains(&words)));
        let found: Vec<&Item> = list.rows.iter().filter(fits).collect();
        let shown = self.keep(found.iter().copied().take(count.unwrap_or(ROWS).min(MOST_ROWS)));
        Ok(json!({"n": found.len(), "all": list.rows.len(), "rows": shown, "groups": list.groups.iter().take(1000).collect::<Vec<_>>()}))
    }

    pub fn rpf_texts(self: &Arc<Self>, words: Option<String>, language: Option<String>, count: Option<usize>) -> Result<Value> {
        let found = self.manager.find_texts(words.unwrap_or_default().trim(), &language.unwrap_or_default(), count.unwrap_or(ROWS).min(MOST_ROWS))?;
        // the game says many lines under several labels: each shows once, with how many other labels say the same
        let mut rows: IndexMap<(&str, &str), (&Item, usize)> = IndexMap::new();
        for item in &found { rows.entry((&item.group, &item.title)).and_modify(|row| row.1 += 1).or_insert((item, 0)); }
        let mut rows: Vec<(&Item, usize)> = rows.into_values().collect();
        rows.sort_by_cached_key(|(item, _)| (item.name.starts_with("0x"), natural(&item.name)));       // labels the game names first, A to Z
        Ok(json!({"rows": rows.into_iter().map(|(item, more)| json!({"path": format!("{}#{}", item.path, item.hash), "n": item.name, "x": item.title, "g": item.group, "in": item.path, "k": more})).collect::<Vec<_>>(),
                  "groups": self.manager.languages()?}))
    }

    pub fn rpf_mining(self: &Arc<Self>, which: String) -> Result<Value> {
        let size = |bytes: Option<u64>| human_size(bytes.unwrap_or(0) as f64);
        if which == "changed" {
            return Ok(self.manager.changed_files(3000)?.into_iter().map(|row| json!({"change": row.change, "path": row.path, "name": row.name, "type": row.kind, "before": size(row.before), "after": size(row.after)})).collect());
        }
        let rows = if which == "types" { self.manager.file_types()? } else { self.manager.archives_read()? };
        Ok(rows.into_iter().map(|row| json!({"path": row.path, "name": row.name, "type": row.kind, "size": row.size, "entries": row.entries, "named": row.named, "note": row.note, "z": size(Some(row.size))})).collect())
    }

    /// Save a list for a spreadsheet program.
    pub fn rpf_csv(self: &Arc<Self>, which: String) -> Result<String> {
        let mm = &self.manager;
        let number = |bytes: Option<u64>| bytes.map(|bytes| bytes.to_string()).unwrap_or_default();
        let (heads, rows): (&[&str], Vec<Vec<String>>) = match which.as_str() {
            "archives" => (&["Archive", "Size", "Files", "Named", "Note"], mm.archives_read()?.into_iter().map(|row| vec![row.name, row.size.to_string(), row.entries.to_string(), row.named.to_string(), row.note]).collect()),
            "types" => (&["Type", "Ending", "Files", "Named", "Size"], mm.file_types()?.into_iter().map(|row| vec![row.name, row.kind, row.entries.to_string(), row.named.to_string(), row.size.to_string()]).collect()),
            "changed" => (&["Change", "File", "Before", "After"], mm.changed_files(usize::MAX >> 1)?.into_iter().map(|row| vec![row.change, row.path, number(row.before), number(row.after)]).collect()),
            "text" => (&["Language", "Label", "Number", "Text"], mm.find_texts("", "", 2_000_000)?.into_iter().map(|item| vec![item.group, item.name, item.hash, item.title]).collect()),
            _ => (&["Name", "Group", "Type", "Size", "Place"], self.listing(&which)?.rows.iter().map(|item| vec![item.name.clone(), item.group.clone(), item.kind.clone(), item.size.to_string(), item.path.clone()]).collect()),
        };
        let Some(target) = self.host.save("Save this list", &format!("{which}.csv"), &[("Spreadsheet", &["csv"])]) else { return Ok(String::new()) };
        Ok(format!("{} rows in {}", thousands(save_list(&target, heads, rows)? as i64), disk::name(&target)))
    }

    // ------------------------------------------------------------ one file
    /// What a file looks like: pictures, a model, sound, text, or nothing but bytes.
    pub fn rpf_view(self: &Arc<Self>, path: String) -> Result<Value> {
        let item = self.item(&path)?;
        if MODELS.contains(&item.kind.as_str()) && !is_loose(&item.path) && item.size <= PREVIEW_LIMIT {
            // the engine shows it as the game does: in its most detailed version, a weapon with its parts, a vehicle with its wheels
            let (address, name) = (utf8_percent_encode(&item.path, ADDRESS), item.name.rsplit_once('.').map_or(item.name.as_str(), |(stem, _)| stem));
            return Ok(json!({"kind": "model", "text": "", "files": [{"src": format!("live/model/{address}"), "n": name}]}));
        }
        if item.name.to_lowercase().ends_with(".bk2") && !is_loose(&item.path) {
            return Ok(json!({"kind": "text", "text": film_words(&self.manager.ask_json("film", json!({"path": item.path}))?), "files": []}));
        }
        let _one = self.files.viewing.lock();
        let shown = self.manager.view_file(&item)?;
        let mut files: Vec<PathBuf> = match shown.kind {
            "pictures" => shown.files.iter().take(60).filter_map(|file| self.readable(file)).collect(),
            "sound" | "model" => shown.files.iter().take(20).cloned().collect(),
            _ => Vec::new(),
        };
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        let mark = format!("{:x}", hasher.finish());
        let rows: Vec<Value> = files.iter().enumerate().map(|(number, file)| json!({"src": format!("view/{mark}/{number}"), "n": disk::stem(file).trim_end_matches(".view")})).collect();
        if !files.is_empty() { self.show(mark, std::mem::take(&mut files)); }
        Ok(json!({"kind": shown.kind, "text": shown.text.chars().take(400_000).collect::<String>(), "files": rows}))
    }

    /// Files that the page may load, for as long as it is likely to show them.
    pub(super) fn show(&self, mark: String, files: Vec<PathBuf>) {
        let mut shown = self.files.shown.lock();
        shown.shift_remove(&mark);
        shown.insert(mark, files);
        while shown.len() > 6 { shown.shift_remove_index(0); }
    }

    /// A picture that a web page can show, no larger than Settings allows.
    pub(super) fn readable(&self, file: &Path) -> Option<PathBuf> {
        let most = match self.chosen("tex").as_str() { "Low" => 512, "High" => 4096, _ => 1024 };
        let target = if file.starts_with(self.manager.paths.tmp()) { disk::with_name(file, format!("{}.view.png", disk::name(file))) } else {
            self.manager.paths.tmp().join("pictures").join(format!("{}.view.png", disk::name(file)))      // beside a file of the game nothing is written
        };
        let fresh = || disk::about(&target).ok().zip(disk::about(file).ok()).is_some_and(|(one, two)| disk::changed(&one) >= disk::changed(&two));
        (fresh() || disk::read(file).and_then(|data| pictures::shrink(&data, &target, most)).is_ok()).then_some(target)
    }

    /// The file as it is, sixteen bytes to a line.
    pub fn rpf_bytes(self: &Arc<Self>, path: String, start: Option<u64>) -> Result<Value> {
        let start = start.unwrap_or(0);
        let (data, size) = self.manager.file_piece(&self.item(&path)?, start, BYTES, 2_000_000)?;
        let rows: Vec<Value> = data.chunks(16).enumerate().map(|(at, line)| {
            let hex: Vec<String> = line.iter().map(|byte| format!("{byte:02x}")).collect();
            let text: String = line.iter().map(|&byte| if (32..127).contains(&byte) { byte as char } else { '.' }).collect();
            json!([format!("{:08X}", start + at as u64 * 16), hex.join(" "), text])
        }).collect();
        Ok(json!({"size": size, "start": start, "rows": rows}))
    }

    pub fn rpf_words(self: &Arc<Self>, path: String) -> Result<String> {
        Ok(self.manager.file_words(&self.item(&path)?)?.chars().take(300_000).collect())
    }

    pub fn rpf_related(self: &Arc<Self>, path: String) -> Result<Value> {
        let rows = if self.manager.index_ready() { self.manager.related_files(&self.item(&path)?)? } else { Vec::new() };
        Ok(self.keep(&rows).into())
    }

    // ------------------------------------------------------------ a mod made of archive files
    pub fn rpf_edit(self: &Arc<Self>, path: String) -> Result<String> {
        let place = self.manager.edit_file(&self.item(&path)?)?;
        self.host.open(&place.to_string_lossy())?;
        Ok(disk::name(place))
    }

    pub fn rpf_replace(self: &Arc<Self>, path: String) -> Result<String> {
        let item = self.item(&path)?;
        let file = self.host.files(&format!("Choose the file that replaces {}", item.name), ANY_FILE, false).pop();
        file.map_or(Ok(String::new()), |file| self.manager.replace_file(&item, &file))
    }

    pub fn rpf_changes(self: &Arc<Self>) -> Result<Value> {
        Ok(self.manager.archives.changes()?.iter().map(|one| json!({"place": one.place, "s": human_size(one.size as f64), "on": one.changed})).collect())
    }

    pub fn rpf_open_change(self: &Arc<Self>, place: String) -> Result<()> {
        let changes = self.manager.archives.changes()?;
        changes.iter().find(|one| one.place == place).map_or(Ok(()), |one| self.host.open(&one.path.to_string_lossy()))
    }

    pub fn rpf_drop(self: &Arc<Self>, place: Option<String>) -> Result<()> {
        self.manager.archives.drop_change(place.as_deref().unwrap_or(""))
    }

    pub fn rpf_install(self: &Arc<Self>, name: String) -> Result<Vec<String>> {
        self.game_is_closed()?;
        let _only = self.manager.alone();
        let name = Some(name.trim()).filter(|name| !name.is_empty()).unwrap_or("My archive mod");
        self.manager.install_archive_changes(name, &self.chosen("who"))
    }

    pub fn rpf_remove(self: &Arc<Self>, name: String) -> Result<()> {
        self.game_is_closed()?;
        let _only = self.manager.alone();
        self.manager.uninstall_archive_mod(&name)
    }

    fn archive_mod_rows(&self) -> Vec<Value> {
        self.manager.archive_mods().unwrap_or_default().iter().map(|one| {
            let version = one["version"].as_str().map_or_else(|| if one["version"].is_null() { String::new() } else { one["version"].to_string() }, str::to_string);
            json!({"n": one["name"], "v": version})
        }).collect()
    }

    // ------------------------------------------------------------ the map
    /// What one part of the map is: its model, its number and the map file that places it.
    pub fn world_part(self: &Arc<Self>, model: usize, name: u32, file: usize) -> Result<Value> {
        let (world, number) = (&self.manager.world, format!("0x{name:08X}"));
        let path = world.line("models.txt", model)?;
        let item = if path.is_empty() { None } else { self.manager.file_at(path.split('#').next().unwrap_or(""))? };
        let title = if path.is_empty() { number.clone() } else { world.title(&path) };
        Ok(json!({"path": path, "row": item.and_then(|item| self.keep([&item]).pop()), "n": title, "number": number, "map": world.line("maps.txt", file)?}))
    }

    pub fn world_find(self: &Arc<Self>, words: String) -> Result<Vec<Value>> {
        self.manager.world_find(&words, 60)
    }

    /// Every place where one model stands.
    pub fn world_places(self: &Arc<Self>, model: u32) -> Result<Value> {
        Ok(json!(self.manager.world.places(model, 500)?))
    }

    /// The interiors of the map: name, place, rooms and what can be put in them.
    pub fn world_interiors(self: &Arc<Self>) -> Result<Vec<Value>> {
        self.manager.world.interior_rows()
    }

    // ------------------------------------------------------------ people, clothes and scenes
    pub fn stage_people(self: &Arc<Self>) -> Result<Value> {
        Ok(json!(self.manager.people()?))
    }

    pub fn stage_clothes(self: &Arc<Self>) -> Result<Value> {
        Ok(json!(self.manager.garments()?))
    }

    pub fn stage_colours(self: &Arc<Self>, path: String) -> Result<Value> {
        self.manager.garment_colours(&path)
    }

    pub fn stage_clips(self: &Arc<Self>, path: String) -> Result<Value> {
        self.manager.clips(&self.item(&path)?.path)
    }

    pub fn stage_scenes(self: &Arc<Self>) -> Result<Value> {
        self.manager.scenes()
    }
}

/// Each file of the game once. A mod in the game folder may carry a copy of a whole archive: those are left out.
pub(super) fn once(mut rows: Vec<Item>) -> Vec<Item> {
    rows.retain(|item| nyxara_manager::gamefiles::from_the_game(&item.path));
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&at| rows[at].path.len());
    let mut seen = HashSet::new();
    let kept: HashSet<usize> = order.into_iter().filter(|&at| seen.insert((rows[at].name.to_lowercase(), rows[at].size))).collect();
    let mut at = 0;
    rows.retain(|_| { at += 1; kept.contains(&(at - 1)) });
    rows
}
