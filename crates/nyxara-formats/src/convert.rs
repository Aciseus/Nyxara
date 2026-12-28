//! `convert`: files of the game in forms that other programs open. Which form a file gets depends on what is in it, or
//! on its type where the contents do not tell (`Job::convert`):
//!
//! - what a plugin takes, as the plugin makes it;
//! - game data, menus and other data as XML, texts and effects as JSON, scripts as a listing;
//! - textures as PNG; as DDS where PNG cannot show them, and where it is asked for;
//! - sounds as Opus in Ogg, or WAV if they are stored without compression; what is said about them as JSON;
//! - models, collisions and navigation meshes as glTF, the height map as PNG; models as OBJ where it is asked for;
//! - the fonts of a menu's movie as TrueType, networks of movements and the list of material presets as JSON;
//! - the times of a film's subtitles as SRT, beside their XML.

use nyxara_core::context::{claim, safe};
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::names::fits;
use nyxara_core::rpf::{Archive, Entry};
use nyxara_core::short::{Kind, Short};
use nyxara_core::{Ctx, NoEntry};
use nyxara_formats::looks::{self, Source};
use nyxara_formats::model::{Drawable, Extras};
use nyxara_formats::pso::{self, Words};
use nyxara_formats::texture::{self, Texture};
use nyxara_formats::{audio::meta, awc, back, bound, dds, font, fxdb, heightmap, model, navmesh, network, presets, rbf, script, shapes, subtitles, surface, texttable, ttpf, vehicle};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub struct Options {
    /// A file in an archive, an archive for all files in it, a texture store, or a texture in a store or a dictionary
    pub path: String,
    /// The folder to write to
    #[arg(short, long, default_value = "out")]
    pub out: PathBuf,
    /// The files of archives in the archive too
    #[arg(short, long)]
    pub recursive: bool,
    /// Textures as DDS files with all their levels, which a mod can have as they are
    #[arg(long)]
    pub dds: bool,
    /// Models as OBJ with their pictures, for programs that do not open glTF. Bones and movements are left out
    #[arg(long, conflicts_with = "join")]
    pub obj: bool,
    /// Only what a mod can have changed and Nyxara can put back into the game's file, such as XML and textures
    #[arg(long, conflicts_with_all = ["join", "obj"])]
    pub editable: bool,
    /// Put all models of the archive with such names into one glTF file, on the bones of --skeleton. It can be given
    /// several times, and a path before the name leads to another archive: "peds.rpf/hand*.zdd"
    #[arg(long, value_name = "NAMES", requires = "skeleton", conflicts_with_all = ["recursive", "dds"])]
    pub join: Vec<String>,
    /// The file whose bones --join uses, with its path. The one of a person is a .zft file
    #[arg(long, value_name = "PATH", requires = "join")]
    pub skeleton: Option<String>,
    /// How worn and dirty weapons are, from 0 to 100
    #[arg(long, value_name = "PERCENT", default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub worn: u8,
}

/// The error for a file that is sound but of a sort that Nyxara cannot read. The text says which files those are.
#[derive(Debug)]
pub struct NotRead(pub &'static str);

impl std::fmt::Display for NotRead {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "{} cannot be converted yet", self.0)
    }
}

impl std::error::Error for NotRead {}

/// The endings of the files this writes, and how the report calls them.
const FORMS: [(&str, &str); 11] = [
    ("xml", "XML"), ("json", "JSON"), ("png", "PNG"), ("dds", "DDS"), ("opus", "Opus"), ("wav", "WAV"), ("glb", "glTF"), ("obj", "OBJ"), ("ttf", "fonts"), ("srt", "subtitles"), ("asm", "script listings"),
];

/// Writes the files and counts them.
#[derive(Default)]
struct Output {
    /// By their endings.
    made: BTreeMap<&'static str, usize>,
    plugin: usize,
    /// Files without another form.
    skipped: usize,
    /// How many of these are of a sort that cannot be read yet.
    not_read: BTreeMap<&'static str, usize>,
    failed: usize,
}

impl Output {
    fn save(&mut self, file: &Path, form: &'static str, bytes: &[u8]) -> Result<()> {
        write(file, form, bytes)?;
        *self.made.entry(form).or_default() += 1;
        Ok(())
    }

    fn missed(&mut self, name: &str, error: &nyxara_core::error::Error) {
        eprintln!("{name}: {error:#}");
        match error.downcast_ref::<NotRead>() {
            Some(NotRead(sort)) => {
                self.skipped += 1;
                *self.not_read.entry(sort).or_default() += 1;
            }
            None => self.failed += 1,
        }
    }

    fn report(&self, json: bool) -> Result<()> {
        let count = |form: &str| self.made.get(form).copied().unwrap_or(0);
        if json {
            let mut counts: serde_json::Map<String, serde_json::Value> = FORMS.iter().map(|(form, _)| (form.to_string(), count(form).into())).collect();
            for (name, number) in [("plugin", self.plugin), ("skipped", self.skipped), ("failed", self.failed)] {
                counts.insert(name.into(), number.into());
            }
            counts.insert("not_read".into(), serde_json::json!(self.not_read));
            println!("{}", serde_json::Value::Object(counts));
        } else {
            let mut made: Vec<String> = FORMS.iter().filter(|(form, _)| count(form) > 0).map(|(form, name)| format!("{} {name}", count(form))).collect();
            if self.plugin > 0 {
                made.push(format!("{} by plugins", self.plugin));
            }
            let made = if made.is_empty() { "nothing".to_string() } else { made.join(", ") };
            println!("Written: {made}. {} files have no other form, {} failed.", self.skipped, self.failed);
            for (sort, number) in &self.not_read {
                println!("{number} of these cannot be converted yet: {sort}");
            }
        }
        ensure!(self.failed == 0, "{} files could not be converted", self.failed);
        Ok(())
    }
}

/// Writes `file` with one more ending, and the folders it is in.
fn write(file: &Path, ending: &str, bytes: &[u8]) -> Result<()> {
    let mut path = file.as_os_str().to_owned();
    path.push(format!(".{ending}"));
    let path = PathBuf::from(path);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// What is the same for every file of a run.
struct Job<'a> {
    ctx: &'a Ctx,
    /// Where the game is, for what models need besides their own file.
    game: Option<&'a Path>,
    words: Words<'a>,
    dds: bool,
    obj: bool,
    editable: bool,
}

impl Job<'_> {
    /// Converts a file. `to` is its path in the output's folder, without the new ending; `only` the one texture that is
    /// wanted of a dictionary.
    fn convert(&self, contents: &[u8], name: &str, first: usize, to: &Path, only: Option<&str>, out: &mut Output) -> Result<()> {
        if let Some(plugin) = self.ctx.plugins.iter().find(|plugin| plugin.handles(name, contents)) {
            write(to, &plugin.ext, &plugin.convert(name, contents)?)?;
            out.plugin += 1;
            return Ok(());
        }
        let target = back::Target { plugins: &self.ctx.plugins, platform: self.ctx.exe.platform, name, contents, first: first as u64 };
        if self.editable && !target.comes_back() {
            out.skipped += 1;
            return Ok(());
        }
        let is_type = |ending: &str| first > 0 && name.ends_with(&self.ctx.exe.platform.ext(ending));
        match contents {
            [b'P', b'S', b'I', b'N', ..] => out.save(to, "xml", pso::in_words(contents, self.words)?.as_bytes()),
            [b'A', b'D', b'A', b'T', ..] => sounds(&self.ctx.short, contents, to, out),
            _ if script::is_program(contents) => out.save(to, "asm", script::Script::read(contents)?.listing(script::Natives::usual())?.as_bytes()),
            _ if fxdb::is_fxdb(contents) => out.save(to, "json", &serde_json::to_vec_pretty(&fxdb::to_json(contents, self.words)?)?),
            _ if contents.starts_with(rbf::MAGIC) => {
                if let Some((_, lines)) = subtitles::read(contents)?.filter(|film| !self.editable && !film.1.is_empty()) {
                    out.save(to, "srt", subtitles::to_srt(&lines, |_| None).as_bytes())?;
                }
                out.save(to, "xml", rbf::to_xml(contents)?.as_bytes())
            }
            _ if presets::is_one(contents) => out.save(to, "json", &serde_json::to_vec_pretty(&presets::to_json(contents)?)?),
            _ if network::is_one(contents) => out.save(to, "json", &serde_json::to_vec_pretty(&network::to_json(contents, self.words)?)?),
            _ if meta::is_one(contents) => {
                let waves = |hash: u32| self.ctx.short.get(hash, Kind::Sound).map(str::to_string);
                out.save(to, "json", &serde_json::to_vec_pretty(&meta::to_json(contents, self.words, &waves)?)?)
            }
            _ if font::is_movie(contents) => fonts(contents, name, to, out),
            _ if texttable::is_table(contents) => self.data(contents, first, to, out),
            _ if is_type("td") => self.dictionary(contents, name, first, to, only, out),
            _ if is_type("vert") => self.model(model::vertex_sets(contents, first)?, contents, name, first, to, out),
            _ if is_type("dr") || is_type("dd") || is_type("ft") => self.model(model::drawables(contents, first)?, contents, name, first, to, out),
            _ if is_type("bn") => {
                let stem = name.rsplit('/').next().unwrap_or(name);
                out.save(to, "glb", &shapes::glb(stem, shapes::collision(stem, bound::meshes(contents, first)?, 0))?)
            }
            _ if is_type("nv") => {
                let stem = name.rsplit('/').next().unwrap_or(name);
                out.save(to, "glb", &shapes::glb(stem, shapes::navmesh_sorts(stem, navmesh::read(contents, first)?))?)
            }
            _ if heightmap::is_one(contents) => out.save(to, "png", &heightmap::picture(contents)?),
            _ => {
                out.skipped += 1;
                Ok(())
            }
        }
    }

    /// Texts, or other game data: both are resources of the same kind.
    fn data(&self, contents: &[u8], first: usize, to: &Path, out: &mut Output) -> Result<()> {
        if let Ok(Some(texts)) = texttable::entries(contents) {
            if texts.is_empty() {
                out.skipped += 1;
                return Ok(());
            }
            let texts: serde_json::Map<_, _> = texts.into_iter().map(|(label, text)| ((self.words)(label).unwrap_or_else(|| format!("0x{label:08X}")), text.into())).collect();
            return out.save(to, "json", &serde_json::to_vec_pretty(&texts)?);
        }
        match pso::to_xml(contents, first as u64, self.words)? {
            Some(xml) => out.save(to, "xml", xml.as_bytes()),
            None => {
                out.skipped += 1;
                Ok(())
            }
        }
    }

    /// The textures of a dictionary, each a file in a folder of the dictionary's name.
    fn dictionary(&self, contents: &[u8], name: &str, first: usize, to: &Path, only: Option<&str>, out: &mut Output) -> Result<()> {
        let mut textures = texture::dictionary(self.ctx.exe.platform, contents, first)?;
        if let Some(only) = only {
            textures.retain(|texture| [&texture.name, &safe(&texture.name)].iter().any(|name| name.eq_ignore_ascii_case(only)));
            ensure!(!textures.is_empty(), "there is no texture {only} in {name}");
        }
        for texture in textures {
            let about = format!("{name}/{}", texture.name);
            let file = to.join(safe(&texture.name));
            let saved = claim(&file, &about).and_then(|()| {
                let (form, bytes) = texture_file(&texture, self.dds)?;
                out.save(&file, form, &bytes)
            });
            if let Err(error) = saved {
                out.missed(&about, &error);
            }
        }
        Ok(())
    }

    fn model(&self, mut drawables: Vec<Drawable>, contents: &[u8], name: &str, first: usize, to: &Path, out: &mut Output) -> Result<()> {
        if drawables.is_empty() {
            out.skipped += 1;
            return Ok(());
        }
        let own = drawables.len();
        if let Some(game) = self.game {
            // the wheels of a vehicle are in files of their own
            let wheels = looks::with_stores(self.ctx, game, |stores| vehicle::wheels_of(&self.ctx.exe, game, name, contents, first, &drawables, &self.ctx.names, Some(stores)));
            drawables.extend(wheels);
        }
        let stem = name.rsplit('/').next().unwrap_or(name);
        if self.obj {
            // its three sorts of files name each other, so they get a folder of their own
            std::fs::create_dir_all(to)?;
            for (file, bytes) in looks::obj(self.ctx, self.game, stem, drawables, Some(Source { contents, first, own })) {
                std::fs::write(to.join(&file), bytes).with_context(|| format!("writing {file}"))?;
            }
            *out.made.entry("obj").or_default() += 1;
            return Ok(());
        }
        out.save(to, "glb", &looks::glb_with(self.ctx, self.game, stem, drawables, self.words, Some(Source { contents, first, own }), &Extras { all: true, ..Extras::default() })?)
    }
}

/// One file for a texture, as a mod can have one only. A PNG shows the largest level of a single picture, so for anything
/// else it is a DDS file.
fn texture_file(texture: &Texture, dds: bool) -> Result<(&'static str, Vec<u8>)> {
    let png = (!dds && texture.depth == 1).then(|| texture.png());
    if let Some(Ok(png)) = png {
        return Ok(("png", png));
    }
    match texture.pictures() {
        Ok(pictures) => Ok(("dds", dds::write(texture, &pictures))),
        // why there is no PNG file says more
        Err(error) => Err(png.and_then(Result::err).unwrap_or(error)),
    }
}

/// The sounds of a bank, each a file in a folder of the bank's name; a single one has the bank's name itself.
fn sounds(short: &Short, contents: &[u8], to: &Path, out: &mut Output) -> Result<()> {
    let sounds = awc::streams(contents)?;
    let mut unknown = None;
    for (number, sound) in sounds.iter().enumerate() {
        let file = if sounds.len() == 1 { to.to_path_buf() } else { to.join(format!("{number:03}_{:08x}{}", sound.hash, short.get(sound.hash, Kind::Sound).map(|name| format!("_{}", safe(name).replace('/', "_"))).unwrap_or_default())) };
        if let Some((ending, bytes)) = sound.file()? {
            out.save(&file, ending, &bytes)?;
        } else if let awc::Content::Unknown = sound.content {
            unknown = Some(sound.codec);
        }
    }
    match unknown {
        None => Ok(()),
        Some(codec) => Err(nyxara_core::error::Error::new(NotRead("sounds of other codecs than Opus and PCM")).context(format!("a sound has the codec {codec}"))),
    }
}

/// The fonts of a movie, each a file in a folder of the movie's name.
fn fonts(contents: &[u8], name: &str, to: &Path, out: &mut Output) -> Result<()> {
    let fonts = font::read(contents)?;
    if fonts.is_empty() { out.skipped += 1; }
    for font in fonts {
        let file = to.join(safe(&font.title()).replace('/', "_"));
        let saved = claim(&file, &format!("{name}/{}", font.title())).and_then(|()| out.save(&file, "ttf", &font.ttf()?));
        if let Err(error) = saved { out.missed(&format!("{name}/{}", font.title()), &error); }
    }
    Ok(())
}

/// A texture's name without the ending that says which form is wanted, and whether that is DDS.
fn wanted_form(name: &str) -> (&str, bool) {
    match name.rsplit_once('.') {
        Some((stem, form)) if form.eq_ignore_ascii_case("dds") => (stem, true),
        Some((stem, form)) if form.eq_ignore_ascii_case("png") => (stem, false),
        _ => (name, false),
    }
}

/// The textures of a store, or the one of them that is wanted.
fn store(ctx: &Ctx, path: &Path, only: Option<&str>, options: &Options, out: &mut Output) -> Result<()> {
    ensure!(options.join.is_empty(), "--join needs an archive, and {} is a texture store", path.display());
    let (only, dds) = only.map_or((None, false), |name| { let (stem, dds) = wanted_form(name); (Some(stem), dds) });
    let store = ttpf::Store::open(path).with_context(|| format!("reading {}", path.display()))?;
    let folder = options.out.join(safe(&path.file_name().unwrap_or_default().to_string_lossy()));
    let textures = match only {
        Some(name) => vec![store.find(name).with_context(|| format!("there is no texture {name} in {}", path.display()))?],
        None => store.textures.iter().collect(),
    };
    for texture in textures {
        let name = only.or(ctx.names.get(texture.hash)).map_or_else(|| format!("{:016x}", texture.hash), safe);
        let saved = store.read(texture).and_then(|texture| texture_file(&texture, options.dds || dds)).and_then(|(form, bytes)| out.save(&folder.join(&name), form, &bytes));
        if let Err(error) = saved {
            out.missed(&format!("{}/{name}", path.display()), &error);
        }
    }
    Ok(())
}

pub fn run(ctx: &Ctx, options: &Options) -> Result<()> {
    let mut out = Output::default();
    let path = &options.path[..];
    let is_store = |path: &str| path.to_ascii_lowercase().ends_with(".ttpf") && Path::new(path).is_file();
    let last = path.rsplit_once(['/', '\\']);
    if is_store(path) {
        store(ctx, Path::new(path), None, options, &mut out)?;
        return out.report(ctx.json);
    }
    if let Some((path, texture)) = last.filter(|(path, _)| is_store(path)) {
        store(ctx, Path::new(path), Some(texture), options, &mut out)?;
        return out.report(ctx.json);
    }

    // a path can go on into a dictionary, to one of its textures
    let dictionary = |error: nyxara_core::error::Error| match last {
        Some((path, texture)) if error.is::<NoEntry>() && path.to_ascii_lowercase().ends_with(&ctx.exe.platform.ext("td")) => match ctx.open(path) {
            Ok((archive, Some(entry))) => Ok((archive, Some(entry), Some(wanted_form(texture)))),
            _ => Err(error),
        },
        _ => Err(error),
    };
    let (archive, entry, texture) = ctx.open(path).map(|(archive, entry)| (archive, entry, None)).or_else(dictionary)?;

    let known = ctx.words()?;
    let words = |hash: u32| known.get(&hash).cloned();
    let job = Job { ctx, game: ctx.program.parent(), words: &words, dds: options.dds || texture.is_some_and(|texture| texture.1), obj: options.obj, editable: options.editable };
    if let Some(skeleton) = &options.skeleton {
        ensure!(entry.is_none(), "--join needs an archive, and {path} is a file");
        join(&job, archive, &options.join, skeleton, &options.out, &mut out)?;
        return out.report(ctx.json);
    }

    let archives = if options.recursive && entry.is_none() { ctx.with_inner(archive) } else { vec![archive] };
    for archive in &archives {
        let one = entry.as_ref().map(std::slice::from_ref);
        for entry in one.unwrap_or(&archive.entries).iter().filter(|entry| !archive.is_archive(entry)) {
            let name = ctx.name(entry);
            let about = format!("{}/{name}", archive.label);
            let to = place(&options.out, archive, &name);
            let done = claim(&to, &about).and_then(|()| archive.read(&ctx.exe, entry)).and_then(|contents| {
                job.convert(&contents, &name, entry.first as usize, &to, texture.map(|texture| texture.0), &mut out)
            });
            if let Err(error) = done {
                out.missed(&about, &error);
            }
        }
    }
    out.report(ctx.json)
}

/// Where the output for a file of an archive goes.
fn place(out: &Path, archive: &Archive, name: &str) -> PathBuf {
    archive.label.split('/').chain(name.split('/')).map(safe).fold(out.to_path_buf(), |path, part| path.join(part))
}

/// Patterns of file names, each with its number, by the archive they are for; None is the one the task is about.
fn by_archive(patterns: &[String]) -> Vec<(Option<&str>, Vec<(usize, &str)>)> {
    let mut groups: Vec<(Option<&str>, Vec<(usize, &str)>)> = vec![(None, Vec::new())];
    for (number, pattern) in patterns.iter().enumerate() {
        let (archive, names) = pattern.rsplit_once(['/', '\\']).map_or((None, &pattern[..]), |(archive, names)| (Some(archive), names));
        match groups.iter_mut().find(|group| group.0 == archive) {
            Some(group) => group.1.push((number, names)),
            None => groups.push((archive, vec![(number, names)])),
        }
    }
    groups
}

/// What `join` has found so far.
#[derive(Default)]
struct Joined {
    parts: Vec<Drawable>,
    /// The files these are from, and those that had nothing but a box in place of a model.
    from: Vec<String>,
    boxes: Vec<String>,
}

impl Joined {
    fn add(&mut self, job: &Job, archive: &Archive, entry: &Entry, name: &str) -> Result<()> {
        let contents = archive.read(&job.ctx.exe, entry)?;
        let first = entry.first as usize;
        let mut drawables = model::drawables(&contents, first)?;
        if let Some(game) = job.game {
            let skin = looks::kits(job.ctx, game).and_then(|kits| model::kit_albedo(&kits, name, &contents));
            let own = model::part_albedo(name, &contents);
            looks::with_stores(job.ctx, game, |stores| {
                surface::finish(job.ctx, game, &mut drawables, &contents, first, name, None, stores);
                for texture in drawables.iter_mut().flat_map(|drawable| &mut drawable.diffuse) {
                    if texture.is_some_and(|texture| stores.holds(texture) || stores.made(texture)) {
                        continue;
                    }
                    // Not a texture of the game: the kit's stands in where the shader names one at all, else the
                    // part's own. For shaders that name none, the kit has only black.
                    let skin = skin.filter(|skin| texture.is_some() && stores.holds(*skin));
                    *texture = skin.or(own).or(*texture);
                }
            });
        }
        let before = self.parts.len();
        for (number, mut drawable) in drawables.into_iter().enumerate() {
            if model::is_stand_in_box(&drawable) {
                self.boxes.push(name.into());
            } else {
                drawable.name = format!("{}_{number}", safe(name));
                self.parts.push(drawable);
            }
        }
        if self.parts.len() > before {
            self.from.push(name.into());
        }
        Ok(())
    }
}

/// The models with such names on one skeleton, in one file with the name of the first that fits the first pattern. A
/// person is made of such parts, some of them in other archives.
fn join(job: &Job, archive: Archive, patterns: &[String], skeleton: &str, to: &Path, out: &mut Output) -> Result<()> {
    let ctx = job.ctx;
    let (holder, entry) = ctx.open(skeleton)?;
    let entry = entry.with_context(|| format!("{skeleton} is an archive, not a file with a skeleton"))?;
    let models = model::drawables(&holder.read(&ctx.exe, &entry)?, entry.first as usize)?;
    let bones = models.into_iter().map(|model| model.bones).find(|bones| bones.iter().any(|bone| bone.parent.is_some()));
    let bones = bones.with_context(|| format!("there is no skeleton in {skeleton}"))?;
    let known = bones.len();

    let mut joined = Joined::default();
    let mut unused: Vec<&str> = patterns.iter().map(String::as_str).collect();
    let (mut main, mut seen) = (None, HashSet::new());
    let label = archive.label.clone();
    let mut archive = Some(archive);
    for (path, patterns) in by_archive(patterns) {
        let archive = match path {
            Some(path) => ctx.open_archive(path)?,
            None => archive.take().context("the archive")?,
        };
        let file = std::fs::canonicalize(&archive.path).unwrap_or_else(|_| archive.path.clone());
        for entry in archive.entries.iter().filter(|entry| entry.first > 0 && !archive.is_archive(entry)) {
            let name = ctx.name(entry);
            let fitting: Vec<usize> = patterns.iter().filter(|(_, pattern)| fits(pattern, &name)).map(|(number, _)| *number).collect();
            if fitting.is_empty() || !["dr", "dd", "ft"].iter().any(|ending| name.ends_with(&ctx.exe.platform.ext(ending))) {
                continue;
            }
            fitting.iter().for_each(|number| unused[*number] = "");
            // two patterns can fit it, and two paths can lead to its archive
            if !seen.insert((file.clone(), archive.start + entry.at)) {
                continue;
            }
            if fitting.contains(&0) && main.is_none() {
                main = Some(name.clone());
            }
            joined.add(job, &archive, entry, &name).with_context(|| format!("{}/{name}", archive.label))?;
        }
    }
    unused.retain(|pattern| !pattern.is_empty());
    ensure!(unused.is_empty(), "--join: no model has such a name: {}", unused.join(", "));
    if !joined.boxes.is_empty() {
        eprintln!("left out, since they have only a box in place of a model: {}", joined.boxes.join(", "));
    }
    ensure!(!joined.parts.is_empty(), "there is nothing to draw in these models");
    eprintln!("{} models joined: {}", joined.from.len(), joined.from.join(", "));

    let drawables = model::join(bones, joined.parts)?;
    let more = drawables[0].bones.len() - known;
    if more > 0 {
        eprintln!("{more} bones of the models are not in {skeleton}, so they do not move with it");
    }
    let main = main.context("--join has no name")?;
    let file = label.split('/').chain(main.split('/')).map(safe).fold(to.to_path_buf(), |path, part| path.join(part));
    out.save(&file, "glb", &looks::glb_with(ctx, job.game, &main, drawables, job.words, None, &Extras { all: true, ..Extras::default() })?)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::convert::*;

    #[test]
    fn what_cannot_be_read_yet_is_no_failure() {
        let mut out = Output::default();
        out.missed("a", &nyxara_core::error::Error::new(NotRead("such files")).context("about a"));
        assert_eq!((out.skipped, out.failed, out.not_read["such files"]), (1, 0, 1));
        assert!(out.report(true).is_ok());
        out.missed("b", &nyxara_core::error::anyhow!("broken"));
        assert_eq!((out.skipped, out.failed), (1, 1));
        assert!(out.report(false).is_err());
    }

    #[test]
    fn patterns_are_grouped_by_their_archive() {
        let patterns = ["head*.zdd", r"H:\g\packs.rpf\hand.rpf\hand*.zdd", "g/f.rpf/feet*.zdd", r"H:\g\packs.rpf\hand.rpf\arm.zdd", "eyes*.zdd"].map(String::from);
        let groups = by_archive(&patterns);
        assert_eq!(groups, [
            (None, vec![(0, "head*.zdd"), (4, "eyes*.zdd")]),
            (Some(r"H:\g\packs.rpf\hand.rpf"), vec![(1, "hand*.zdd"), (3, "arm.zdd")]),
            (Some("g/f.rpf"), vec![(2, "feet*.zdd")]),
        ]);
        assert_eq!([wanted_form("a.b.DDS"), wanted_form("a.png"), wanted_form("a.b")], [("a.b", true), ("a", false), ("a.b", false)]);
    }

    /// One texture of a dictionary, by its name in any case, and as DDS if the name says so.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn one_texture_of_a_dictionary() {
        let Some((folder, mut ctx)) = nyxara_core::testing::game() else { return };
        ctx.program = folder.join("game_scarlett_master.exe");
        let out = std::env::temp_dir().join(format!("nyxara-texture-{}", std::process::id()));
        let convert = |texture: &str| {
            let path = format!("{}/textures.rpf/textures/ui/ui_pausemenu.rpf/pausemenu_textures.ztd/{texture}", folder.display());
            run(&ctx, &Options { path, out: out.clone(), recursive: false, dds: false, obj: false, editable: false, join: Vec::new(), skeleton: None, worn: 0 })
        };
        convert("index_map").unwrap();
        convert("INDEX_SETTINGS.dds").unwrap();
        assert!(convert("none").is_err());
        let files = nyxara_core::context::files_in(&out, true).unwrap();
        let names: Vec<_> = files.iter().map(|file| file.file_name().unwrap().to_string_lossy()).collect();
        assert_eq!(names, ["index_map.png", "index_settings.dds"]);
        std::fs::remove_dir_all(out).unwrap();
    }

    /// The textures of the game become files, or are of a sort that is known not to: all in dictionaries, and every so
    /// many in stores (NYXARA_STEP). NYXARA_PART takes only the archives and stores that have it in their path.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn all_textures_of_the_game() {
        use rayon::prelude::*;
        use std::sync::Mutex;
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let part = std::env::var("NYXARA_PART").unwrap_or_default();
        let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(20);
        let out = Mutex::new(Output::default());
        let count = |about: String, made: Result<(&'static str, Vec<u8>)>| {
            let mut out = out.lock().unwrap();
            match made {
                Ok((form, _)) => *out.made.entry(form).or_default() += 1,
                Err(error) => out.missed(&about, &error),
            }
        };
        for archive in ctx.archives(&folder).unwrap().iter().filter(|archive| archive.label.contains(&part)) {
            let entries: Vec<_> = archive.entries.iter().filter(|entry| entry.first > 0 && ctx.name(entry).ends_with(&ctx.exe.platform.ext("td"))).collect();
            entries.par_iter().for_each(|entry| {
                let about = format!("{}/{}", archive.label, ctx.name(entry));
                match archive.read(&ctx.exe, entry).and_then(|contents| texture::dictionary(ctx.exe.platform, &contents, entry.first as usize)) {
                    Ok(textures) => textures.iter().for_each(|texture| count(format!("{about}/{}", texture.name), texture_file(texture, false))),
                    Err(error) => count(about, Err(error)),
                }
            });
        }
        let is_store = |file: &PathBuf| file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("ttpf")) && file.to_string_lossy().contains(&part);
        // one store after another, so that no thread holds more than one texture
        for file in nyxara_core::context::files_in(&folder, true).unwrap().into_iter().filter(is_store) {
            let store = ttpf::Store::open(&file).unwrap();
            store.textures.par_iter().step_by(step).for_each(|texture| count(format!("{}/{:016x}", file.display(), texture.hash), store.read(texture).and_then(|texture| texture_file(&texture, false))));
        }
        out.into_inner().unwrap().report(false).unwrap();
    }
}
