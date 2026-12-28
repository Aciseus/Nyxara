//! The way back: makes a file of the game from the forms that `convert.rs` gives it, after someone changed them. The
//! game's own file is always the base. What a form does not show stays as it is there, and a form without changes gives
//! the same file again.
//!
//! A form is either all of a file (`thing.zmap.xml`) or a part of it, in a folder of the file's name (`wall.ztd/a.png`).
//! What does what:
//!
//! - `.json`: texts by their labels. Several mods can each have one.
//! - `.xml`: game data.
//! - `.glb`: the shapes of a model.
//! - `.png`, `.dds`: a texture of a dictionary, which has to keep its size.
//! - sound files: a sound of a bank, by its number and hash (`003_0427cff8.wav`), or a new one (`new_door.wav`).
//! - `.patch.json`: changes at some places, see `patch.rs`. These come after everything else.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::platform::Platform;
use nyxara_core::plugin::Plugin;
use nyxara_core::safe;
use nyxara_formats::awc::{self, Bank};
use nyxara_formats::texture::{self, Given};
use nyxara_formats::{modeledit, patch, pso, rbf, texttable};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SOUNDS: [&str; 5] = ["opus", "wav", "ogg", "flac", "mp3"];
const NEW_SOUND: &str = "new_";
const NO_FORM: &str = "only a new file of the same kind";

pub fn is_sound(ending: &str) -> bool {
    SOUNDS.iter().any(|known| known.eq_ignore_ascii_case(ending))
}

/// Whether files with this ending can be a form of a whole file.
pub fn is_whole(ending: &str) -> bool {
    is_sound(ending) || ["json", "xml", "glb"].iter().any(|known| known.eq_ignore_ascii_case(ending))
}

/// Whether they can be a form of a whole file or a part of one.
pub fn is_form(ending: &str) -> bool {
    is_whole(ending) || ["png", "dds"].iter().any(|known| known.eq_ignore_ascii_case(ending))
}

/// A text file that someone saved. Some programs put a mark before the text, which is left out.
pub fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    // in texts with two bytes for a letter, one of them is zero for most letters
    let wide = [&[0xFF, 0xFE], &[0xFE, 0xFF]].iter().any(|mark| bytes.starts_with(*mark)) || bytes.contains(&0);
    match String::from_utf8(bytes) {
        Ok(text) if !wide => Ok(text.strip_prefix('\u{FEFF}').map(str::to_string).unwrap_or(text)),
        _ => bail!("{} is saved in {}: save it as UTF-8", path.display(), if wide { "UTF-16, which some programs call Unicode" } else { "an old encoding" }),
    }
}

/// A file of the game that gets changed.
pub struct Target<'a> {
    pub plugins: &'a [Plugin],
    pub platform: &'static Platform,
    pub name: &'a str,
    pub contents: &'a [u8],
    /// The length of its first block, or 0 if it has none.
    pub first: u64,
}

/// A form of it. The stem of one that is the whole file is empty.
struct Form<'a> {
    stem: &'a str,
    ending: String,
    path: &'a Path,
}

fn listed(forms: &[Form]) -> String {
    forms.iter().map(|form| form.path.display().to_string()).collect::<Vec<_>>().join(", ")
}

/// Two mods can have the same part, of which the later one counts. In one folder nobody could tell which one does.
fn no_doubles<'a>(what: &str, forms: impl Iterator<Item = (String, &'a Path)>) -> Result<()> {
    let mut seen = BTreeMap::new();
    for (part, path) in forms {
        if let Some(other) = seen.insert((part.clone(), path.parent()), path) {
            bail!("there are two files for the {what} {part}, {} and {}: only one of them can be used", other.display(), path.display());
        }
    }
    Ok(())
}

impl Target<'_> {
    /// The file with the changes of these forms, each given by its name (`.xml` for a whole file, `a.png` for a part) and
    /// its path. Those of later mods come later.
    pub fn change(&self, files: &[(String, PathBuf)]) -> Result<Vec<u8>> {
        let (patches, files): (Vec<_>, Vec<_>) = files.iter().partition(|(name, _)| patch::stem(name) == Some(""));
        let forms: Vec<Form> = files.into_iter().map(|(name, path)| {
            let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
            Form { stem, ending: ending.to_ascii_lowercase(), path }
        }).collect();
        let contents = if forms.is_empty() { self.contents.to_vec() } else { self.from_forms(&forms)? };
        patches.into_iter().try_fold(contents, |contents, (_, file)| patch::apply(file, self.name, self.contents, self.first, contents))
    }

    /// The forms it has.
    fn takes(&self) -> &'static str {
        let is_type = |ending: &str| self.first > 0 && self.name.ends_with(&self.platform.ext(ending));
        match self.contents {
            contents if texttable::is_table(contents) && matches!(texttable::entries(contents), Ok(Some(_))) => "texts, as .json",
            contents if contents.starts_with(b"PSIN") || contents.starts_with(rbf::MAGIC) || texttable::is_table(contents) => "game data, as .xml",
            _ if is_type("td") => "its textures, as .png or .dds in a folder of its name",
            _ if ["dr", "dd", "ft"].into_iter().any(is_type) => "a model, as .glb",
            _ => NO_FORM,
        }
    }

    /// Whether a form of it can be worked back into it. Others are only for reading.
    pub fn comes_back(&self) -> bool {
        self.contents.starts_with(b"ADAT") || !self.takes().starts_with(NO_FORM)
    }

    /// The one form that there can be.
    fn only<'b>(&self, forms: &'b [Form]) -> Result<&'b Path> {
        match forms {
            [form] => Ok(form.path),
            _ => bail!("several files are for all of it, {}: only one of them can be used", listed(forms)),
        }
    }

    fn from_forms(&self, forms: &[Form]) -> Result<Vec<u8>> {
        let whole = |ending: &str| forms.iter().all(|form| form.stem.is_empty() && form.ending == ending);
        let is_type = |ending: &str| self.first > 0 && self.name.ends_with(&self.platform.ext(ending));
        let read = |path: &Path| std::fs::read(path).with_context(|| format!("reading {}", path.display()));
        if let [form] = forms {
            if let Some(plugin) = self.plugins.iter().find(|plugin| whole(&plugin.ext.to_ascii_lowercase()) && plugin.handles(self.name, self.contents)) {
                return plugin.back(self.name, self.contents, &read(form.path)?).with_context(|| format!("the plugin {} makes these files, but cannot turn them back", plugin.name))?;
            }
        }
        match self.contents {
            contents if whole("json") && texttable::is_table(contents) => {
                let mut texts = Vec::new();
                for form in forms {
                    texts.extend(texttable::from_json(read_text(form.path)?.as_bytes()).with_context(|| format!("reading {}", form.path.display()))?);
                }
                texttable::apply(contents, &texts)
            }
            contents if whole("xml") && (contents.starts_with(b"PSIN") || texttable::is_table(contents)) => pso::apply(contents, self.first, &read_text(self.only(forms)?)?),
            contents if whole("xml") && contents.starts_with(rbf::MAGIC) => rbf::apply(&read_text(self.only(forms)?)?),
            contents if whole("glb") && ["dr", "dd", "ft"].into_iter().any(is_type) => {
                let path = self.only(forms)?;
                modeledit::apply(contents, self.first as usize, &read(path)?).with_context(|| path.display().to_string())
            }
            _ if is_type("td") => self.textures(forms),
            [b'A', b'D', b'A', b'T', ..] => self.sounds(forms),
            _ => bail!("nothing in it is made from such files: {}. It takes {}", listed(forms), self.takes()),
        }
    }

    fn textures(&self, forms: &[Form]) -> Result<Vec<u8>> {
        no_doubles("texture", forms.iter().map(|form| (form.stem.to_string(), form.path)))?;
        let textures = texture::dictionary(self.platform, self.contents, self.first as usize)?;
        let mut contents = self.contents.to_vec();
        for form in forms {
            ensure!(["png", "dds"].contains(&&form.ending[..]), "{}: a texture is made from a .png or .dds file of its name", form.path.display());
            let called = |same: fn(&str, &str) -> bool| textures.iter().find(|texture| same(&safe(&texture.name), form.stem));
            let texture = called(|one, other| one == other).with_context(|| match called(str::eq_ignore_ascii_case) {
                Some(near) => format!("it has no texture {}, but {}: the letters have to be the same, so the file should be {}.{}", form.stem, near.name, safe(&near.name), form.ending),
                None => format!("it has no texture {}", form.stem),
            })?;
            Given::open(form.path)?.put(texture, &mut contents).with_context(|| form.path.display().to_string())?;
        }
        Ok(contents)
    }

    fn sounds(&self, forms: &[Form]) -> Result<Vec<u8>> {
        let mut bank = Bank::read(self.contents)?;
        let streams = bank.streams()?;
        if let Some(form) = forms.iter().find(|form| !SOUNDS.contains(&&form.ending[..])) {
            bail!("{}: a sound is made from a file of one of the kinds {}", form.path.display(), SOUNDS.join(", "));
        }
        let (new, old): (Vec<&Form>, Vec<&Form>) = forms.iter().partition(|form| form.stem.starts_with(NEW_SOUND));
        let mut chosen = Vec::new();
        for form in old {
            let place = || form.path.display().to_string();
            let number = if form.stem.is_empty() { 0 } else {
                let named = form.stem.split_once('_').and_then(|(number, hash)| Some((number.parse::<usize>().ok()?, hash)));
                let (number, hash) = named.with_context(|| format!("{}: the name has to be the number and the hash of a sound, such as 003_0427cff8.wav", place()))?;
                let stream = streams.get(number).with_context(|| format!("{}: there is no sound {number}, only {}", place(), streams.len()))?;
                let right = u32::from_str_radix(hash, 16).is_ok_and(|hash| stream.is_named(hash));
                ensure!(right, "{}: the sound {number} is {:08x}, not {hash}, so the file should be {number:03}_{:08x}.{}", place(), stream.hash, stream.hash, form.ending);
                number
            };
            chosen.push((number, form.path));
        }
        no_doubles("sound", chosen.iter().map(|(number, path)| (number.to_string(), *path)))?;

        let read = |path: &Path| std::fs::read(path).with_context(|| format!("reading {}", path.display()));
        let mut changes = BTreeMap::new();
        for (number, path) in chosen {
            let stream = streams.get(number).with_context(|| format!("{}: the bank has no sounds", path.display()))?;
            changes.insert(number, stream.fitting(&read(path)?).with_context(|| path.display().to_string())?);
        }
        let mut changed = bank.replace(changes.into_iter().collect())?;
        for form in new {
            bank.add(awc::name_hash(&form.stem[NEW_SOUND.len()..]), &read(form.path)?).with_context(|| form.path.display().to_string())?;
            changed = true;
        }
        if changed { bank.write() } else { Ok(self.contents.to_vec()) }
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::platform::XBOX_SERIES;
    use nyxara_core::testing::Folder;
    use nyxara_formats::awc::tests::bank;
    use nyxara_formats::back::*;
    use nyxara_formats::picture::tests::Drawn as _;
    use nyxara_formats::sound::wav_file;

    fn target<'a>(name: &'a str, contents: &'a [u8], first: u64) -> Target<'a> {
        Target { plugins: &[], platform: &XBOX_SERIES, name, contents, first }
    }

    fn why(target: &Target, files: &[(&str, &Path)]) -> String {
        let files: Vec<(String, PathBuf)> = files.iter().map(|(name, path)| (name.to_string(), path.to_path_buf())).collect();
        format!("{:#}", target.change(&files).expect_err("an error"))
    }

    fn change(target: &Target, name: &str, path: PathBuf) -> Vec<u8> {
        target.change(&[(name.into(), path)]).unwrap()
    }

    #[test]
    fn game_data_and_texts() {
        let folder = Folder::new();
        let data = rbf::tests::sample(None);
        let target = target("x.zmt", &data, 0);
        assert_eq!(change(&target, ".xml", folder.file("x.xml", rbf::to_xml(&data).unwrap().as_bytes())), data);
        assert!(change(&target, ".XML", folder.file("x.xml", b"<rbf><A n=\"int:1\"/></rbf>")) != data);
        let [one, two] = ["a/x.xml", "b/x.xml"].map(Path::new);
        assert!(why(&target, &[(".xml", one), (".xml", two)]).contains("only one of them can be used"));
        assert!(why(&target, &[(".glb", one)]).contains("nothing in it is made from such files"));

        let table = texttable::making::table();
        let target = self::target("t", &table, 0);
        let wanted = texttable::apply(&table, &[(0x7C40_7083, "Money".into())]).unwrap();
        assert_eq!(change(&target, ".JSON", folder.file("t.json", b"\xEF\xBB\xBF{\r\n  \"0x7C407083\": \"Money\"\r\n}\r\n")), wanted);
        let wide: Vec<u8> = "\u{FEFF}{}".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let error = why(&target, &[(".json", &folder.file("wide.json", &wide))]);
        assert!(error.contains("wide.json is saved in UTF-16") && error.contains("save it as UTF-8"), "{error}");
        assert!(why(&target, &[(".json", &folder.file("old.json", b"{\"0x7C407083\": \"Tom\xE1s\"}"))]).contains("an old encoding"));
        // a patch comes after the other forms, wherever it is in the list
        let target = self::target("x.meta", b"one", 0);
        assert!(why(&target, &[(".patch.json", &folder.file("p.json", b"{\"patches\": [{\"find\": \"one\", \"replace\": \"\"}]}"))]).contains("which x.meta it is for"));
    }

    /// A dictionary with one texture that is called Busy.
    fn dictionary() -> (Vec<u8>, u64) {
        use nyxara_core::resource::making::Put;
        const FIRST: usize = 0x200;
        let mut file = vec![0; FIRST + 0x1000];
        for (at, to) in [(0x20, 0x40), (0x30, 0x50), (0x50, 0x60), (0x90, 0x120)] {
            file.put_address(at, to);
        }
        file.put(0x28, [1, 0]);
        file.put(0x38, [1, 0]);
        file.put(0x68, 1024u32.to_le_bytes());
        file.put(0x6C, [4, 0]);
        file.put(0x78, 0x6000_0000u64.to_le_bytes());
        file.put(0x98, [32, 0, 32, 0, 1, 0, 0, 28, 5, 0, 1]);
        file.put(0x128, *b"Busy\0");
        (file, FIRST as u64)
    }

    #[test]
    fn textures() {
        let folder = Folder::new();
        let (contents, first) = dictionary();
        let target = target("x.ztd", &contents, first);
        let picture = folder.picture("m/x.ztd/Busy.png", 32, [1, 2, 3, 4]);
        let new = change(&target, "Busy.PNG", picture.clone());
        assert!(new.len() == contents.len() && new[first as usize..].chunks(4).all(|pixel| pixel == [1, 2, 3, 4]));
        assert!(why(&target, &[("busy.png", &picture)]).contains("it has no texture busy, but Busy: the letters have to be the same, so the file should be Busy.png"));
        assert!(why(&target, &[("Other.png", &picture)]).ends_with("it has no texture Other") && why(&target, &[("Busy.jpg", &picture)]).contains("a .png or .dds"));
        let error = why(&target, &[("Busy.png", &picture), ("Busy.dds", Path::new("no/Busy.dds")), ("Busy.dds", &folder.file("m/x.ztd/Busy.dds", b""))]);
        assert!(error.contains("two files for the texture Busy") && error.contains("Busy.png") && !error.contains("no/"), "{error}");
        assert!(why(&target, &[("Busy.png", &folder.picture("small.png", 16, [0; 4]))]).contains("small.png"));
    }

    #[test]
    fn sounds() {
        let folder = Folder::new();
        let samples = |number: i16| number.to_le_bytes().repeat(3);
        let contents = bank(0x20_0000, &[(awc::PCM, 8000, 3, samples(1)), (awc::PCM, 8000, 3, samples(2))]);
        let target = target("s.awc", &contents, 0);
        let content = |file: &[u8], number: usize| awc::streams(file).unwrap()[number].wav().unwrap()[44..].to_vec();
        let new = folder.file("m1/s/a.wav", &wav_file(1, 8000, samples(5)));
        let later = folder.file("m2/s/a.wav", &wav_file(1, 8000, samples(6)));
        for name in ["001_00001001.wav", "1_1001.MP3", "001_aaaa0001.flac"] {
            let file = change(&target, name, new.clone());
            assert_eq!([content(&file, 0), content(&file, 1)], [samples(1), samples(5)], "{name}");
        }
        // the first one without a name; a file that is the same; of two mods the later one
        assert_eq!(content(&change(&target, ".wav", new.clone()), 0), samples(5));
        assert_eq!(change(&target, ".wav", folder.file("same.wav", &wav_file(1, 8000, samples(1)))), contents);
        let both = target.change(&[("000_1000.wav".into(), new.clone()), ("000_1000.wav".into(), later)]).unwrap();
        assert_eq!(content(&both, 0), samples(6));
        let added = change(&target, "new_00000005.wav", new.clone());
        assert_eq!([content(&added, 0), content(&added, 1), content(&added, 2)], [samples(5), samples(1), samples(2)]);

        assert!(why(&target, &[("000_1000.wav", &new), ("000_00001000.opus", &new)]).contains("two files for the sound 0"));
        assert!(why(&target, &[("001_11111111.wav", &new)]).contains("the sound 1 is 00001001, not 11111111, so the file should be 001_00001001.wav"));
        assert!(why(&target, &[("001_00001001.aac", &new)]).contains("one of the kinds opus, wav") && why(&target, &[("door.wav", &new)]).contains("003_0427cff8.wav"));
        assert!(why(&target, &[("007_00001001.wav", &new)]).contains("only 2") && why(&target, &[(".wav", Path::new("no/a.wav"))]).contains("reading no"));
        assert!(why(&target, &[("new_00001000.wav", &new)]).contains("already has a sound"));
    }

    /// Every so many dictionaries of the game (NYXARA_STEP): all textures as files and back give the same dictionary. A
    /// texture that loses nothing as PNG also comes back from that, if all of it was gone before.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn textures_of_the_game() {
        let Some((game, ctx)) = nyxara_core::testing::game() else { return };
        let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(50);
        let (mut number, mut dictionaries, mut textures, mut pictures, mut left) = (0, 0, BTreeMap::new(), 0, BTreeMap::new());
        for archive in ctx.archives(&game).unwrap() {
            for entry in archive.entries.iter().filter(|entry| entry.kind == Some(5) && entry.first > 0) {
                number += 1;
                if number % step != 0 {
                    continue;
                }
                let (contents, name, folder) = (archive.read(&ctx.exe, entry).unwrap(), ctx.name(entry), Folder::new());
                let mut files = Vec::new();
                for texture in texture::dictionary(ctx.exe.platform, &contents, entry.first as usize).unwrap() {
                    // several pictures in one file do not go back
                    if texture.depth > 1 {
                        continue;
                    }
                    let all = match texture.pictures() {
                        Ok(all) => all,
                        Err(error) => {
                            *left.entry(format!("{}: {error:#}", texture.format.dds)).or_insert(0) += 1;
                            continue;
                        }
                    };
                    let file = format!("{}.dds", safe(&texture.name));
                    files.push((file.clone(), folder.file(&file, &nyxara_formats::dds::write(&texture, &all))));
                    *textures.entry(texture.format.dds).or_insert(0) += 1;
                    if let (24 | 28 | 29 | 34 | 49 | 61 | 65, Ok(png)) = (texture.format.dds, texture.png()) {
                        let mut gone = contents.clone();
                        let place = texture.at..texture.at + texture.data.len();
                        gone[place.clone()].fill(0);
                        let mut empty = texture;
                        empty.data.fill(0);
                        empty.replace(&mut gone, &nyxara_formats::picture::Picture::read(&png).unwrap()).unwrap();
                        empty.data = gone[place].to_vec();
                        assert!(empty.first_level().unwrap() == all[0][0], "{}/{name}/{}", archive.label, empty.name);
                        pictures += 1;
                    }
                }
                let target = Target { plugins: &[], platform: ctx.exe.platform, name: &name, contents: &contents, first: entry.first };
                assert!(files.is_empty() || target.change(&files).unwrap() == contents, "{}/{name}", archive.label);
                dictionaries += 1;
            }
        }
        println!("{dictionaries} of {number} dictionaries are the same again; textures by format: {textures:?}, {pictures} also from PNG, without a file: {left:#?}");
        assert!(dictionaries > 0);
    }
}
