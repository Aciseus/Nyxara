//! Saving things of the game on this computer: files, textures, sounds, pictures and films. Nothing is ever written over.

use base64::prelude::{Engine, BASE64_STANDARD};
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::App;
use nyxara_manager::archives::{free, is_loose};
use nyxara_manager::disk;
use nyxara_manager::util::{human_size, safe_name};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What was saved and where, so that the window can show the path and copy it.
pub(super) fn saved(files: &[PathBuf], folder: &Path) -> Value {
    let (one, home) = match files { [one] => (one.as_path(), one.parent().unwrap_or(folder)), _ => (folder, folder) };
    json!({"path": one, "folder": home, "n": files.len()})
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map(|(stem, _)| stem).filter(|stem| !stem.is_empty()).unwrap_or(name)
}

fn is_number(text: &str) -> bool {
    (1..=16).contains(&text.len()) && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_picture(kind: &str) -> Result<()> {
    if !["png", "dds"].contains(&kind) {
        bail!("This is not a texture.");
    }
    Ok(())
}

impl App {
    pub fn rpf_export(self: &Arc<Self>, path: String, original: Option<bool>, worn: Option<f64>) -> Result<Value> {
        let (mm, item) = (&self.manager, self.item(&path)?);
        let Some(folder) = self.host.folder("Where should the copy go?") else { return Ok(Value::Null) };
        if original.unwrap_or(false) {                   // one file, with the name it has in the game
            let target = free(folder.join(safe_name(&item.name)));
            mm.save_original(&item.path, &target)?;
            return Ok(saved(&[target], &folder));
        }
        let (worn, name) = (worn.unwrap_or(0.0).clamp(0.0, 100.0) as u32, item.name.to_lowercase());
        // the file of a whole weapon holds no more than where its parts go: it is saved the way it is shown
        if name.starts_with("w_") && [".zdr", ".zdd", ".zft"].iter().any(|ending| name.ends_with(ending)) && !is_loose(&item.path) {
            let whole = mm.ask_engine("glb", json!({"path": item.path, "worn": worn, "whole": true}))?;
            if !whole.is_empty() {
                let target = free(folder.join(safe_name(&item.name) + ".glb"));
                disk::write(&target, whole)?;
                return Ok(saved(&[target], &folder));
            }
        }
        let holder = disk::Box::new(&mm.paths.tmp(), "tmp")?;
        let made = mm.export_file(&item.path, &holder, worn)?;
        if let [one] = &made[..] {
            let target = free(folder.join(disk::name(one)));
            disk::shift(one, &target)?;
            return Ok(saved(&[target], &folder));
        }
        let home = free(folder.join(safe_name(stem(&item.name))));
        disk::make_dir(&home)?;
        let files = made.iter().map(|file| { let target = free(home.join(disk::name(file))); disk::shift(file, &target)?; Ok(target) }).collect::<Result<Vec<_>>>()?;
        Ok(saved(&files, &home))
    }

    /// Open the folder of something that was saved.
    pub fn show_saved(self: &Arc<Self>, path: String) -> Result<()> {
        let place = Path::new(&path);
        if !place.exists() {
            bail!("That file is no longer there.");
        }
        self.host.open(&if place.is_dir() { place } else { place.parent().unwrap_or(place) }.to_string_lossy())
    }

    /// What a model is made of: its textures and where each is kept, its materials, size and place in the archive.
    pub fn rpf_parts(self: &Arc<Self>, path: String) -> Result<Value> {
        let mut data = self.manager.ask_json("parts", json!({"path": self.item(&path)?.path}))?;
        for texture in data["textures"].as_array_mut().into_iter().flatten() {
            texture["z"] = texture["bytes"].as_f64().filter(|bytes| *bytes > 0.0).map(human_size).unwrap_or_default().into();
        }
        Ok(data)
    }

    fn texture(&self, number: &str, kind: &str) -> Result<Vec<u8>> {
        self.manager.ask_engine("save", json!({"hash": number, "kind": kind}))
    }

    pub fn rpf_save_texture(self: &Arc<Self>, number: String, name: String, kind: Option<String>) -> Result<Value> {
        let kind = kind.unwrap_or_else(|| "png".into());
        is_picture(&kind)?;
        if !is_number(&number) {
            bail!("This is not a texture.");
        }
        let Some(folder) = self.host.folder("Where should the texture go?") else { return Ok(Value::Null) };
        let target = free(folder.join(format!("{}.{kind}", safe_name(if name.is_empty() { &number } else { &name }))));
        disk::write(&target, self.texture(&number, &kind)?)?;
        Ok(saved(&[target], &folder))
    }

    /// All textures of a model, in a folder with its name.
    pub fn rpf_save_textures(self: &Arc<Self>, path: String, kind: Option<String>) -> Result<Value> {
        let kind = kind.unwrap_or_else(|| "png".into());
        is_picture(&kind)?;
        let (item, parts) = (self.item(&path)?, self.rpf_parts(path)?);
        let held: Vec<&Value> = parts["textures"].as_array().into_iter().flatten().filter(|texture| texture["file"].as_str().is_some_and(|file| !file.is_empty())).collect();
        if held.is_empty() {
            bail!("No texture store of your game holds the textures of this model.");
        }
        let Some(folder) = self.host.folder("Where should the textures go?") else { return Ok(Value::Null) };
        let home = free(folder.join(safe_name(stem(&item.name))));
        disk::make_dir(&home)?;
        let files = held.into_iter().map(|texture| {
            let number = texture["hash"].as_str().unwrap_or("");
            let name = texture["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(number);
            let target = free(home.join(format!("{}.{kind}", safe_name(name))));
            disk::write(&target, self.texture(number, &kind)?)?;
            Ok(target)
        }).collect::<Result<Vec<_>>>()?;
        Ok(saved(&files, &home))
    }

    // ------------------------------------------------------------ sound
    /// The streams of a sound bank: place, number, channels, seconds (nothing when it can't be played), form, channel of a song.
    pub fn rpf_sounds(self: &Arc<Self>, path: String) -> Result<Value> {
        self.manager.ask_json("sounds", json!({"path": self.item(&path)?.path}))
    }

    /// How many streams these banks have and how long they play.
    pub fn rpf_banks(self: &Arc<Self>, paths: Vec<String>) -> Result<Value> {
        let wanted = paths.iter().take(200).map(|path| Ok(self.item(path)?.path)).collect::<Result<Vec<_>>>()?;
        if wanted.is_empty() {
            return Ok(json!({}));
        }
        let said = self.manager.ask_json("banks", json!({"paths": wanted}))?;
        Ok(Value::Object(wanted.into_iter().zip(said.as_array().cloned().unwrap_or_default()).collect()))
    }

    /// One sound, or several, into a folder the user chooses.
    pub fn rpf_save_sound(self: &Arc<Self>, path: String, places: Vec<u64>, kind: Option<String>) -> Result<Value> {
        let (item, listed, wave) = (self.item(&path)?, self.rpf_sounds(path)?, kind.as_deref().unwrap_or("wav") == "wav");
        let streams = listed.as_array().cloned().unwrap_or_default();
        let wanted: Vec<&Value> = places.iter().filter_map(|place| streams.iter().find(|row| row[0] == *place && !row[3].is_null())).collect();
        if wanted.is_empty() {
            bail!("There is no sound here that can be saved.");
        }
        let Some(mut folder) = self.host.folder("Where should the sound go?") else { return Ok(Value::Null) };
        let name = safe_name(stem(&item.name));
        if wanted.len() > 1 {
            folder = free(folder.join(&name));
            disk::make_dir(&folder)?;
        }
        let files = wanted.into_iter().map(|row| {
            let (place, number) = (row[0].as_u64().unwrap_or(0), row[1].as_str().map_or_else(|| row[1].to_string(), str::to_string));
            let data = self.manager.ask_engine("sound", json!({"path": item.path, "at": place, "wav": wave}))?;
            let target = free(folder.join(format!("{name}_{place:03}_{number}.{}", if wave || row[4] == 0 { "wav" } else { "opus" })));
            disk::write(&target, data)?;
            Ok(target)
        }).collect::<Result<Vec<_>>>()?;
        Ok(saved(&files, &folder))
    }

    // ------------------------------------------------------------ pictures and films of what is on screen
    pub fn save_picture(self: &Arc<Self>, name: String, data: String) -> Result<Value> {
        let picture = BASE64_STANDARD.decode(data).ok().filter(|data| data.starts_with(b"\x89PNG")).ok_or_else(|| anyhow!("This is not a picture."))?;
        let Some(folder) = self.host.folder("Where should the picture go?") else { return Ok(Value::Null) };
        let target = free(folder.join(safe_name(&name) + ".png"));
        disk::write(&target, picture)?;
        Ok(saved(&[target], &folder))
    }

    /// A film grows in Nyxara's own folder while it is recorded, and moves to its place at the end.
    pub fn film_start(self: &Arc<Self>) -> Result<u64> {
        let mut films = self.files.films.lock();
        let number = films.iter().map(|(number, _)| *number).max().unwrap_or(0) + 1;
        let file = self.manager.paths.tmp().join(format!("film_{number}.mp4"));
        disk::write(&file, b"")?;
        films.push((number, file));
        Ok(number)
    }

    pub fn film_part(self: &Arc<Self>, number: u64, data: String) -> Result<()> {
        let films = self.files.films.lock();
        let (_, file) = films.iter().find(|(one, _)| *one == number).ok_or_else(|| anyhow!("This film is not being recorded."))?;
        std::fs::File::options().append(true).open(file)?.write_all(&BASE64_STANDARD.decode(data)?)?;
        Ok(())
    }

    pub fn film_end(self: &Arc<Self>, number: u64, name: String, keep: Option<bool>) -> Result<Value> {
        let film = {
            let mut films = self.files.films.lock();
            let at = films.iter().position(|(one, _)| *one == number).ok_or_else(|| anyhow!("This film is not being recorded."))?;
            films.remove(at).1
        };
        let folder = if keep.unwrap_or(true) && disk::size(&film)? > 0 { self.host.folder("Where should the video go?") } else { None };
        let Some(folder) = folder else {
            disk::remove(&film)?;
            return Ok(Value::Null);
        };
        let target = free(folder.join(safe_name(&name) + ".mp4"));
        disk::shift(&film, &target)?;
        Ok(saved(&[target], &folder))
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::app::saving::*;

    #[test]
    fn one_file_is_shown_itself_and_several_by_their_folder() {
        let [one, two] = ["home/a.png", "home/b.png"].map(PathBuf::from);
        assert_eq!(saved(&[one.clone()], Path::new("home")), json!({"path": "home/a.png", "folder": "home", "n": 1}));
        assert_eq!(saved(&[one, two], Path::new("home")), json!({"path": "home", "folder": "home", "n": 2}));
        assert!(is_number("0abc") && !is_number("0ABC") && !is_number("") && !is_number("../x"));
        assert_eq!([stem("a.b.zdr"), stem(".zdr"), stem("a")], ["a.b", ".zdr", "a"]);
    }
}
