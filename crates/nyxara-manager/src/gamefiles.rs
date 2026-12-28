//! The index of the whole game: every archive, file and text, read once by the engine and searched at once after that.
//! `nyxara-index` makes it; here it is asked.

use nyxara_core::error::Result;
use nyxara_manager::archives::{Item, Stopped, Tell};
use nyxara_manager::args;
use nyxara_manager::engine::Watch;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{natural, seconds_now};
use nyxara_manager::{disk, windows};
use parking_lot::Mutex;
use rusqlite::{params_from_iter, types::Value as Cell, Connection, Row};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// As in `nyxara-index`.
const FORMAT: &str = "1";
pub const TEXTS_SHOWN: usize = 20_000;

/// What the endings mean. The archives hold a number for the type; the game's own program gives the ending for it.
const TYPES: [(&str, &str); 47] = [
    ("rpf", "Rage Package File"), ("ttpf", "Texture Store"), ("ztd", "Texture Dictionary"), ("zft", "Fragment Model"), ("zdd", "Model Dictionary"), ("zdr", "Model"), ("texture", "Texture"),
    ("awc", "Sound Bank"), ("zmt", "Game Data"), ("zmap", "Map Placement"), ("ztyp", "Map Types"), ("zpm", "Map Data"), ("zcd", "Clip Dictionary"), ("zpt", "Particle Effects"),
    ("znv", "Navigation Mesh"), ("zscript", "Game Script"), ("zascd", "Animation Scene"), ("zas", "Animation Scene"), ("mrf", "Move Network"), ("gfx", "Interface Movie"), ("bk2", "Bink Video"),
    ("zbn", "Collision"), ("zbft", "Collision"), ("zldbmt", "Text Table"), ("zkit", "Parts Kit"), ("zcov", "Cover Points"), ("zhdat", "Height Data"), ("zfc", "Shader Data"),
    ("zlfc", "Shader Data"), ("exe", "Application"), ("dll", "Application Extension"), ("dat", "Binary Data"), ("bin", "Binary Data"), ("xml", "XML Document"), ("txt", "Text Document"),
    ("json", "JSON Document"), ("meta", "Meta Document"), ("ini", "Settings File"), ("alignmentchunk", "Alignment Chunk"), ("png", "Picture"), ("jpg", "Picture"), ("dds", "Texture"),
    ("ico", "Icon"), ("rbf", "Binary XML"), ("pso", "Game Data"), ("lnk", "Link"), ("", "RAGE Object"),
];

pub fn type_name(ending: &str, name: &str) -> String {
    let mut ending = ending.to_lowercase();
    if ending.is_empty() { ending = name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase()).unwrap_or_default(); }
    if let Some((_, name)) = TYPES.iter().find(|(known, _)| *known == ending) {
        return name.to_string();
    }
    if ending.len() < 16 && ending.chars().all(char::is_alphanumeric) { format!("{} File", ending.to_uppercase()) } else { "RAGE Object".into() }
}

/// The sound banks of audio.rpf have no names the game lets out, so no ending either: every nameless file of its banks is one (their
/// first bytes are ADAT).
const SOUND_BANKS: &str = "audio.rpf/sfx/";

macro_rules! models { ($rest:literal) => { concat!("e.type IN ('zft','zdd','zdr') AND ", $rest) }; }

/// The lists of one kind of file: which entries belong there. `f` is the folder, `e` the entry.
const LISTS: [(&str, &str); 11] = [
    ("vehicles", models!(r"f.path LIKE '%/vehicles\_%.rpf%' ESCAPE '\' AND f.path NOT LIKE '%wheels%' AND f.path NOT LIKE '%metadata%'")),
    ("characters", models!("(f.path LIKE '%metaped_frag%' OR (f.path LIKE '%/ped%' AND e.type='zft'))")),
    ("clothes", r"e.type IN ('zdd','zdr') AND f.path LIKE '%metapeds\_%' ESCAPE '\'"),
    ("weapons", models!(r"e.name LIKE 'w\_%' ESCAPE '\'")),
    ("animations", "e.type='zcd' AND f.path NOT LIKE '%cine.rpf%'"),
    ("cutscenes", "((e.type='zcd' AND f.path LIKE '%cine.rpf%') OR e.type IN ('bk2','cut') OR e.name LIKE '%.bk2')"),
    ("audio", "(e.type='awc' OR e.name LIKE '%.awc' OR (e.type='' AND f.path LIKE 'audio.rpf/sfx/%'))"),
    ("shaders", "(f.path LIKE '%shaders.rpf%' OR f.path LIKE '%/shaders%') AND e.type<>'rpf'"),
    ("map", "e.type IN ('zmap','ztyp','znv','zhdat','zpm')"),
    ("interiors", r"e.type IN ('zmap','ztyp','zbn','zdr','zdd','zft') AND (f.path LIKE '%interior%' OR e.name LIKE 'int\_%' ESCAPE '\')"),
    ("scripts", "e.type='zscript'"),
];

/// Where the files of a list mostly lie, to read those archives first.
const FIRST: [(&str, &str); 11] = [
    ("vehicles", "pack"), ("characters", "pack"), ("clothes", "pack"), ("weapons", r"data\.rpf|pack"), ("animations", "anim"), ("cutscenes", "movie|cine|anim"), ("audio", "audio"),
    ("text", r"data\.rpf|common"), ("shaders", "shader"), ("map", "level"), ("interiors", "level|pack"),
];

/// The letters after `w_` in the model names of Rockstar's games.
const WEAPONS: [(&str, &str); 13] = [
    ("ar", "Assault rifle"), ("sb", "Submachine gun"), ("sg", "Shotgun"), ("pi", "Pistol"), ("sr", "Sniper rifle"), ("mg", "Machine gun"), ("lr", "Heavy weapon"), ("ex", "Explosive"),
    ("me", "Melee"), ("am", "Ammunition"), ("ammo", "Ammunition"), ("at", "Attachment"), ("kit", "Kit"),
];

/// Up to three versions of a model lie side by side: `name` is what is seen of it far away, `name_hi` the thing itself.
const MODELS: [&str; 4] = ["vehicles", "characters", "weapons", "interiors"];

pub fn has_list(key: &str) -> bool {
    LISTS.iter().any(|(name, _)| *name == key)
}

/// A name without the mark of its detail.
pub fn without_detail(name: &str) -> &str {
    let cut = name.len().checked_sub(3).filter(|&at| name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case("_hi"))
        .or_else(|| name.len().checked_sub(4).filter(|&at| name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case("_mid")));
    cut.map_or(name, |at| &name[..at])
}

/// Whether a file is in an archive of the game itself, and not in one that a mod brought along. Mod loaders have folders of their own in
/// the game folder, with copies of archives.
pub fn from_the_game(path: &str) -> bool {
    let end = path.to_lowercase().find(".rpf").map_or(0, |at| at + 1);
    !pattern!(r"(?i)(?:^|/)(?:plugins|archives|mods|stream)/").is_match(path.get(..end).unwrap_or(path))
}

pub fn plain(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(plain, _)| plain)
}

fn escape(text: &str) -> String {
    pattern!(r"([\\%_])").replace_all(text, r"\$1").into_owned()
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
}

fn group_of(key: &str, name: &str, folder: &str) -> String {
    match key {
        "weapons" => {
            let kind = plain(name).split('_').nth(1).unwrap_or("");
            WEAPONS.iter().find(|(letters, _)| *letters == kind).map_or("Other", |(_, name)| name).into()
        }
        // core.radiostation.flash_fm.rpf: Radiostation flash fm
        "audio" if folder.starts_with(SOUND_BANKS) => {
            let bank = folder[SOUND_BANKS.len()..].split('/').next().unwrap_or("");
            let bank = bank.strip_prefix("core.").unwrap_or(bank);
            capital(&bank.strip_suffix(".rpf").unwrap_or(bank).replace(['.', '_'], " "))
        }
        "vehicles" => pattern!(r"(?i)/vehicles_([^/]+)\.rpf").captures(folder).map_or("Other".into(), |found| capital(&found[1].replace('_', " "))),
        _ => {
            let last = folder.rsplit('/').next().unwrap_or("");
            if folder.to_lowercase().ends_with(".rpf") { plain(last) } else { last }.into()
        }
    }
}

/// One name per language: the story and minigame packs (`american_story000`) and an earlier index's spelling ("American story000") count
/// as the language itself.
pub fn language_name(stem: &str) -> String {
    let stem = pattern!(r"[\s_]+").replace_all(&stem.trim().to_lowercase(), "_").into_owned();
    let stem = pattern!(r"_(final|rel)$").replace(&stem, "").into_owned();
    let stem = pattern!(r"_[a-z]+\d+$").replace(&stem, "").into_owned();
    match stem.as_str() {
        "american" => "English".into(),
        "brazilian" => "Portuguese (Brazil)".into(),
        "chinesesimp" => "Chinese (Simplified)".into(),
        "chinesetrad" => "Chinese (Traditional)".into(),
        "mexican" => "Spanish (Mexico)".into(),
        "spanish" => "Spanish (Spain)".into(),
        "" => "Other".into(),
        other => capital(&other.replace('_', " ")),
    }
}

pub struct GameFiles {
    pub file: PathBuf,
    /// The list the user looks at: what it needs is read first.
    first: Mutex<(String, Option<PathBuf>)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub archives: u64,
    pub files: u64,
    pub names: u64,
    pub texts: u64,
    pub unread: u64,
    pub why: String,
}

/// An archive that was read, or a type of file: how much there is of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Share {
    pub path: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    pub entries: u64,
    pub named: u64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Changed {
    pub change: String,
    pub path: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub before: Option<u64>,
    pub after: Option<u64>,
}

const COLUMNS: &str = "f.path, e.name, e.type, e.size, e.stored, e.offset, e.hash, e.known FROM entries e JOIN folders f ON f.id=e.folder";

fn made_item(folder: String, name: String, mut kind: String, size: u64, stored: u64, offset: Option<u64>, hash: String, known: bool) -> Item {
    if kind.is_empty() && folder.starts_with(SOUND_BANKS) { kind = "awc".into(); }
    Item { path: format!("{folder}/{name}"), name, kind, size, stored, offset, hash, known, folder, ..Item::default() }
}

fn read_item(row: &Row) -> rusqlite::Result<Item> {
    Ok(made_item(row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?))
}

impl GameFiles {
    pub fn new(root: &Path) -> Self {
        Self { file: root.join("game_index.db"), first: Mutex::new(("files".into(), None)) }
    }
}

impl Manager {
    fn open_index(&self) -> Result<Connection> {
        let base = Connection::open(&self.files.file)?;
        base.busy_timeout(Duration::from_secs(30))?;
        // the log is cut back to 64 MB, not kept at its largest; the memory is as much as it needs, up to what Settings allows
        let most: i64 = match self.settings().look("mem") { "1 GB" => 1, "4 GB" => 4, "8 GB" => 8, _ => 2 };
        base.execute_batch(&format!("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA journal_size_limit=67108864; PRAGMA cache_size=-{}; PRAGMA mmap_size={};", most << 20, most << 30))?;
        Ok(base)
    }

    fn ask_index<T>(&self, question: &str, values: Vec<Cell>, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        if !self.files.file.is_file() {
            return Ok(Vec::new());
        }
        let base = self.open_index()?;
        let mut found = base.prepare(question)?;
        let rows = found.query_map(params_from_iter(values), read)?.collect::<rusqlite::Result<Vec<T>>>()?;
        Ok(rows)
    }

    fn count_index(&self, question: &str) -> Result<u64> {
        Ok(self.ask_index(question, vec![], |row| row.get(0))?.pop().unwrap_or(0))
    }

    // ------------------------------------------------------------ making it
    fn index_is_ours(&self) -> Result<bool> {
        let (about, game) = (self.ask_index("SELECT key, value FROM about", vec![], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?, self.game_folder()?);
        let says = |key: &str| about.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
        Ok(says("game") == Some(&*game.to_string_lossy()) && says("format") == Some(FORMAT))
    }

    /// Whether there is an index of the folder that is chosen now. It may be out of date.
    pub fn index_ready(&self) -> bool {
        self.index_is_ours().unwrap_or(false) && self.count_index("SELECT count(*) FROM about WHERE key='finished' AND value='1'").is_ok_and(|count| count > 0)
    }

    /// Whether something of the folder that is chosen now has been read, so that lists can show a part already.
    pub fn index_begun(&self) -> bool {
        self.index_is_ours().unwrap_or(false) && self.count_index("SELECT EXISTS(SELECT 1 FROM files WHERE entries>0)").is_ok_and(|any| any > 0)
    }

    /// Files that are new, gone or different since the index was made. An archive that was read before and that another program still has
    /// open for writing (a download, an update) keeps its earlier reading until it has been let go.
    pub fn index_outdated(&self) -> Result<Vec<String>> {
        let mut now: BTreeMap<String, (u64, i64)> = self.loose_files()?.into_iter().map(|(item, date)| (item.name, (item.size, date / 1_000_000_000))).collect();
        let game = self.game_folder()?;
        let rows = self.ask_index("SELECT path, size, date, entries FROM files", vec![], |row| Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?, row.get::<_, i64>(2)?, row.get::<_, Option<u64>>(3)?)))?;
        let mut old = Vec::new();
        for (path, size, date, entries) in rows {
            match now.remove(&path) {
                Some(here) if here == (size, date) => {}
                Some(_) if [".rpf", ".ttpf"].contains(&disk::ending(&path).as_str()) && entries.is_some_and(|count| count > 0) && windows::being_written(&game.join(&path)) => {}
                _ => old.push(path),
            }
        }
        old.extend(now.into_keys());
        old.sort();
        Ok(old)
    }

    /// The user opened this list. What it needs is read next, also in a reading that is under way.
    pub fn look_at(&self, which: &str) {
        let mut first = self.files.first.lock();
        first.0 = which.to_lowercase();
        if let Some(file) = &first.1 {
            let words = FIRST.iter().find(|(name, _)| *name == first.0).map_or("", |(_, words)| words);
            let _ = disk::write(file, words);            // only the order
        }
    }

    /// Read what is new or different. `tell` hears how far it is.
    pub fn update_index(&self, tell: Tell, stopped: Stopped, again: bool) -> Result<Summary> {
        if !self.has_names() { self.get_names(tell, stopped)?; }         // without it, files show as numbers; they are read all the same
        let (game, mods, holder) = (self.game_folder()?, self.settings().mods(), disk::Box::new(&std::env::temp_dir(), "nyxara-reading-")?);
        let file = holder.join("first.txt");
        self.files.first.lock().1 = Some(file.clone());
        let which = self.files.first.lock().0.clone();
        self.look_at(&which);
        // reading <share of 1> <what it is at>
        let hears = |line: &str| if let Some((share, text)) = line.strip_prefix("reading ").and_then(|line| line.split_once(' ')) {
            if let Ok(share) = share.parse() { tell(text, share); }
        };
        let mut arguments = args!["index", game, "--index", &self.files.file, "--first", file];
        if let Some(mods) = mods { arguments.extend(args!["--without", mods]); }
        if again { arguments.extend(args!["--again"]); }
        let done = self.run_engine(arguments, Watch { on_line: Some(&hears), stopped: Some(stopped), limit: 0 });
        self.files.first.lock().1 = None;
        done?;
        tell("Finished", 1.0);
        self.index_summary()
    }

    // ------------------------------------------------------------ using it
    pub fn index_summary(&self) -> Result<Summary> {
        let two = |question: &str| -> Result<(u64, u64)> { Ok(self.ask_index(question, vec![], |row| Ok((row.get(0)?, row.get(1)?)))?.pop().unwrap_or_default()) };
        let (archives, files) = two("SELECT count(*), coalesce(sum(entries),0) FROM files WHERE entries IS NOT NULL")?;
        let (unread, why) = self.ask_index("SELECT count(*), min(note) FROM files WHERE note<>'' AND date=-1", vec![], |row| Ok((row.get(0)?, row.get::<_, Option<String>>(1)?)))?.pop().unwrap_or_default();
        Ok(Summary { archives, files, names: self.count_index("SELECT count(*) FROM entries WHERE known=1")?, texts: self.count_index("SELECT count(*) FROM texts")?, unread, why: why.unwrap_or_default() })
    }

    /// Files anywhere below a folder, the best first. What `words` can say is in `nyxara-index`.
    pub fn find_files(&self, words: &str, below: &str, most: usize) -> Result<Vec<Item>> {
        if !self.index_begun() {
            return Ok(Vec::new());
        }
        #[derive(serde::Deserialize)]
        struct Found { rows: Vec<(String, String, String, u64, u64, Option<u64>, String, bool)> }
        let found: Found = serde_json::from_slice(&self.ask_engine("search", json!({"index": self.files.file, "words": words, "below": below, "most": most}))?)?;
        Ok(found.rows.into_iter().map(|(folder, name, kind, size, stored, offset, hash, known)| made_item(folder, name, kind, size, stored, offset, hash, known)).collect())
    }

    /// Folder and name of the game's files whose folder and name are like these patterns.
    pub fn names_like(&self, folder: &str, name: &str) -> Result<Vec<(String, String)>> {
        let rows = self.ask_index(r"SELECT f.path, e.name FROM entries e JOIN folders f ON f.id=e.folder WHERE f.path LIKE ? ESCAPE '\' AND e.name LIKE ? ESCAPE '\' ORDER BY f.path, e.name",
                                  vec![folder.to_string().into(), name.to_string().into()], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        Ok(rows.into_iter().filter(|(folder, _)| from_the_game(folder)).collect())
    }

    /// The files of one list, each with the group it belongs to.
    pub fn files_of(&self, key: &str) -> Result<Vec<Item>> {
        let (_, belongs) = LISTS.iter().find(|(name, _)| *name == key).ok_or_else(|| nyxara_core::error::anyhow!("There is no list called {key}."))?;
        let mut rows = self.ask_index(&format!("SELECT {COLUMNS} WHERE {belongs}"), vec![], read_item)?;
        if key == "scripts" {
            return Ok(rows);
        }
        rows.retain(|item| from_the_game(&item.path));
        rows = shortest(rows, |item| item.path.len());
        for item in &mut rows { item.group = group_of(key, &item.name, &item.folder); }
        if MODELS.contains(&key) {                       // the most detailed version stands for the model
            let mut best: indexmap::IndexMap<_, ((bool, u64), Item)> = indexmap::IndexMap::new();
            for mut item in rows {
                let name = without_detail(plain(&item.name)).to_string();
                let rank = (plain(&item.name).to_lowercase().ends_with("_hi"), item.size);
                let same = (item.folder.to_lowercase(), name.to_lowercase(), item.kind.clone());
                if key == "vehicles" { item.title = name; }
                if best.get(&same).is_none_or(|(known, _)| rank > *known) { best.insert(same, (rank, item)); }
            }
            rows = best.into_values().map(|(_, item)| item).collect();
        }
        rows.sort_by_cached_key(|item| (!item.known, natural(item.shown())));
        Ok(rows)
    }

    /// Files that share the name of a model: its textures, its other versions and, for a weapon, its parts.
    pub fn related_files(&self, item: &Item) -> Result<Vec<Item>> {
        let name = without_detail(plain(&item.name));
        if !item.known || name.chars().count() < 3 {
            return Ok(Vec::new());
        }
        let start = escape(name);
        let rows = self.ask_index(&format!(r"SELECT {COLUMNS} WHERE (e.name LIKE ? ESCAPE '\' OR e.name LIKE ? ESCAPE '\') AND e.known=1 ORDER BY e.name, f.path LIMIT 200"),
                                  vec![format!("{start}.%").into(), format!(r"{start}\_%").into()], read_item)?;
        Ok(rows.into_iter().filter(|found| found.path != item.path).collect())
    }

    /// One file by its whole path.
    pub fn file_at(&self, path: &str) -> Result<Option<Item>> {
        let Some((folder, name)) = path.rsplit_once('/') else { return Ok(None) };
        Ok(self.ask_index(&format!("SELECT {COLUMNS} WHERE f.path=? AND e.name=? LIMIT 1"), vec![folder.to_string().into(), name.to_string().into()], read_item)?.pop())
    }

    /// The files of these numbers that are of these types, by number. If the game has one several times, the shortest path counts.
    pub fn models_of(&self, hashes: &[String], types: &[&str]) -> Result<HashMap<String, String>> {
        let mut found: HashMap<String, String> = HashMap::new();
        for part in hashes.chunks(500) {
            let marks = |count: usize| vec!["?"; count].join(",");
            let values = types.iter().map(|one| one.to_string()).chain(part.iter().cloned()).map(Cell::from).collect();
            for item in self.ask_index(&format!("SELECT {COLUMNS} WHERE e.type IN ({}) AND e.hash IN ({})", marks(types.len()), marks(part.len())), values, read_item)? {
                if !from_the_game(&item.path) { continue; }
                let known = found.entry(item.hash).or_insert_with(|| item.path.clone());
                if item.path.len() < known.len() { *known = item.path; }
            }
        }
        Ok(found)
    }

    /// Each language's name, with the spellings its rows carry (an index made by an earlier version kept the packs apart).
    fn stored_languages(&self) -> Result<BTreeMap<String, Vec<(String, u64)>>> {
        let mut names: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
        for (stored, count) in self.ask_index("SELECT language, count(*) FROM texts GROUP BY language", vec![], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))? {
            names.entry(language_name(&stored)).or_default().push((stored, count));
        }
        Ok(names)
    }

    pub fn languages(&self) -> Result<Vec<(String, u64)>> {
        Ok(self.stored_languages()?.into_iter().map(|(name, rows)| (name, rows.iter().map(|(_, count)| count).sum())).collect())
    }

    /// The names under which the texts of a language are stored.
    pub fn spoken(&self, language: &str) -> Result<Vec<String>> {
        Ok(self.stored_languages()?.remove(language).unwrap_or_default().into_iter().map(|(name, _)| name).collect())
    }

    /// What the game says and shows. `title` is the text, `name` its label.
    pub fn find_texts(&self, words: &str, language: &str, most: usize) -> Result<Vec<Item>> {
        let stored: Vec<String> = if language.is_empty() { Vec::new() } else { self.spoken(language)? };
        if !language.is_empty() && stored.is_empty() || !self.index_begun() {
            return Ok(Vec::new());
        }
        let answer = self.ask_engine("texts", json!({"index": self.files.file, "words": words, "languages": stored, "most": most}))?;
        let rows: Vec<(String, String, String, Option<String>, String)> = serde_json::from_slice(&answer)?;
        Ok(rows.into_iter().map(|(path, spoken, hash, label, text)| {
            let label = label.filter(|label| !label.is_empty());
            Item { path, group: language_name(&spoken), known: label.is_some(), name: label.unwrap_or_else(|| format!("0x{}", hash.to_uppercase())), hash, size: text.chars().count() as u64, title: text, kind: "text".into(), ..Item::default() }
        }).collect())
    }

    /// The version of the game, from its own files.
    pub fn game_version(&self) -> String {
        let text = self.game_folder().and_then(|game| disk::head(game.join("AppxManifest.xml"), 200_000)).unwrap_or_default();
        pattern!(r#"<Identity[^>]*\bVersion="([\d.]+)""#).captures(&String::from_utf8_lossy(&text)).map(|found| found[1].to_string()).unwrap_or_default()
    }

    pub fn archives_read(&self) -> Result<Vec<Share>> {
        self.ask_index("SELECT f.path, f.size, f.entries, f.note, (SELECT sum(known) FROM entries WHERE file=f.id) FROM files f WHERE f.entries IS NOT NULL ORDER BY f.size DESC", vec![], |row| {
            let path: String = row.get(0)?;
            Ok(Share { name: path.clone(), path, kind: String::new(), size: row.get(1)?, entries: row.get(2)?, note: row.get::<_, Option<String>>(3)?.unwrap_or_default(), named: row.get::<_, Option<u64>>(4)?.unwrap_or(0) })
        })
    }

    pub fn file_types(&self) -> Result<Vec<Share>> {
        self.ask_index("SELECT type, count(*), sum(known), sum(size) FROM entries GROUP BY type ORDER BY count(*) DESC", vec![], |row| {
            let kind: String = row.get(0)?;
            Ok(Share { name: type_name(&kind, ""), kind, entries: row.get(1)?, named: row.get(2)?, size: row.get(3)?, ..Share::default() })
        })
    }

    /// What the last reading found to be new, gone or different.
    pub fn changed_files(&self, most: usize) -> Result<Vec<Changed>> {
        self.ask_index("SELECT change, path, type, before, after FROM changes LIMIT ?", vec![(most as i64).into()], |row| {
            let path: String = row.get(1)?;
            Ok(Changed { change: row.get(0)?, name: path.rsplit('/').next().unwrap_or("").into(), path, kind: row.get(2)?, before: row.get(3)?, after: row.get(4)? })
        })
    }
}

/// Each file of the game once: a file found twice counts at the place with the shorter path.
pub fn shortest(rows: Vec<Item>, long: impl Fn(&Item) -> usize) -> Vec<Item> {
    let mut first: HashMap<(String, u64), usize> = HashMap::new();
    for (at, item) in rows.iter().enumerate() {
        let best = first.entry((item.name.to_lowercase(), item.size)).or_insert(at);
        if (long(item), &item.path) < (long(&rows[*best]), &rows[*best].path) { *best = at; }
    }
    let kept: std::collections::HashSet<usize> = first.into_values().collect();
    rows.into_iter().enumerate().filter(|(at, _)| kept.contains(at)).map(|(_, item)| item).collect()
}

/// Write a list for a spreadsheet program. A leading = + - @ would be run as a formula there, so it is defused.
pub fn save_list(path: &Path, heads: &[&str], rows: impl IntoIterator<Item = Vec<String>>) -> Result<usize> {
    let cell = |text: &str| {
        let safe = if text.starts_with(['=', '+', '-', '@', '\t']) && text.parse::<f64>().is_err() { format!("'{text}") } else { text.into() };
        if safe.contains(['"', ',', '\n', '\r']) { format!("\"{}\"", safe.replace('"', "\"\"")) } else { safe }
    };
    let line = |cells: &[&str]| cells.iter().map(|one| cell(one)).collect::<Vec<_>>().join(",") + "\r\n";
    let (mut out, mut count) = (String::from("\u{feff}") + &line(heads), 0);
    for row in rows {
        out += &line(&row.iter().map(String::as_str).collect::<Vec<_>>());
        count += 1;
    }
    disk::write(path, out)?;
    Ok(count)
}

/// The time, for names that must not be there yet.
pub fn stamp() -> u64 {
    seconds_now() as u64
}

#[cfg(test)]
mod tests {
    use nyxara_manager::gamefiles::*;

    #[test]
    fn groups_come_from_names_and_folders() {
        assert_eq!(group_of("weapons", "w_pi_pistol_hi.zdr", "a.rpf"), "Pistol");
        assert_eq!(group_of("audio", "x", "audio.rpf/sfx/core.radiostation.flash_fm.rpf"), "Radiostation flash fm");
        assert_eq!(group_of("vehicles", "x", "pack/a.rpf/vehicles_super_cars.rpf"), "Super cars");
        assert_eq!(group_of("map", "x", "levels.rpf/downtown.rpf"), "downtown");
    }

    #[test]
    fn languages_have_one_name() {
        for stem in ["american", "american_final", "American story000", "american_rel"] { assert_eq!(language_name(stem), "English", "{stem}"); }
        assert_eq!(language_name("german"), "German");
    }

    #[test]
    fn copies_that_mods_brought_do_not_count() {
        assert!(from_the_game("pack/dlc.rpf/mods/x.zdr") && from_the_game("common.rpf/a"));
        assert!(!from_the_game("mods/rpf/common.rpf/a") && !from_the_game("Plugins/x/common.rpf/a"));
    }

    #[test]
    fn detail_marks_are_left_out() {
        assert_eq!([without_detail("car_hi"), without_detail("car_MID"), without_detail("car"), without_detail("hi")], ["car", "car", "car", "hi"]);
    }
}
