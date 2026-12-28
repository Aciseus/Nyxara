//! Pictures and pieces of the game that the page loads by an address of their own: `live/…`, `cover/…`, `pic/…`, `face/…`, `view/…`,
//! `art/…`. Everything in an address is checked, and nothing outside these few places is ever given.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::{files::MODELS, App};
use nyxara_manager::config::{program_dir, resource_dir};
use nyxara_manager::disk;
use nyxara_manager::util::safe_rel;
use nyxara_manager::world::TABLES;
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use std::path::PathBuf;

const GLB: &str = "model/gltf-binary";
const BYTES: &str = "application/octet-stream";
const PICTURES: [&str; 5] = [".png", ".jpg", ".jpeg", ".webp", ".bmp"];

/// What a browser calls a file with this ending.
fn sort_of(ending: &str) -> &'static str {
    match ending {
        ".png" => "image/png", ".jpg" | ".jpeg" => "image/jpeg", ".webp" => "image/webp", ".bmp" => "image/bmp", ".glb" => GLB, ".wav" => "audio/wav", ".ogg" | ".opus" => "audio/ogg",
        ".mp3" => "audio/mpeg", ".flac" => "audio/flac", ".json" => "application/json", _ => BYTES,
    }
}

fn number<T: std::str::FromStr>(text: Option<&&str>) -> Result<T> {
    text.and_then(|text| text.parse().ok()).ok_or_else(|| anyhow!("There is nothing here."))
}

impl App {
    /// The answer to an address of the page, with what it is. `address` is its path, as the browser writes it.
    pub fn answer(&self, address: &str) -> Result<(Vec<u8>, &'static str)> {
        let path = percent_decode_str(address.trim_start_matches('/')).decode_utf8()?;
        let (kind, rest) = path.split_once('/').unwrap_or((&path, ""));
        if kind == "live" {
            return self.live(rest);
        }
        let file = self.file_for(kind, rest)?.filter(|file| file.is_file()).ok_or_else(|| anyhow!("There is nothing here."))?;
        Ok((disk::read(&file)?, sort_of(&disk::ending(&file))))
    }

    fn file_for(&self, kind: &str, rest: &str) -> Result<Option<PathBuf>> {
        let (mm, rest) = (&self.manager, safe_rel(rest)?);
        Ok(match kind {
            "art" => self.art(&disk::stem(&rest)),
            "cover" => mm.state.get_mod(&rest)?.and_then(|one| one.thumbnail).filter(|name| !name.is_empty()).map(|name| mm.paths.staging().join(&rest).join("docs").join(name)),
            "pic" if pattern!(r"^[0-9a-f]{32}$").is_match(&rest) => Some(mm.paths.catalog().join("thumbs").join(format!("{rest}.jpg"))),
            "face" if pattern!(r"^\d+\.jpg$").is_match(&rest) => Some(self.faces().join(rest)),
            "view" => rest.split_once('/').and_then(|(mark, number)| self.files.shown.lock().get(mark)?.get(number.parse::<usize>().ok()?).cloned()),
            _ => None,
        })
    }

    /// A background picture. Pictures in assets/art beside Nyxara.exe come before the ones inside it.
    fn art(&self, name: &str) -> Option<PathBuf> {
        for folder in [program_dir().join("assets").join("art"), resource_dir().join("art")] {
            let mut files: Vec<PathBuf> = disk::list(folder).unwrap_or_default().into_iter().filter(|file| PICTURES.contains(&disk::ending(file).as_str())).collect();
            files.sort();
            if files.is_empty() { continue; }
            let mine = files.iter().find(|file| disk::stem(file).eq_ignore_ascii_case(name));
            let at = name.bytes().last().unwrap_or(b'A').wrapping_sub(b'A') as usize % files.len();
            return Some(mine.unwrap_or(&files[at]).clone());
        }
        None
    }

    fn live(&self, path: &str) -> Result<(Vec<u8>, &'static str)> {
        let (mm, (what, rest)) = (&self.manager, path.split_once('/').unwrap_or((path, "")));
        let ask = |what: &str, more: Value| mm.ask_engine(what, more);
        let parts: Vec<&str> = rest.split('/').collect();
        let (first, later) = rest.split_once('/').unwrap_or((rest, ""));
        let is_texture = |text: &str| pattern!(r"^[0-9a-f]{1,16}$").is_match(text);
        Ok(match what {
            "world" if ["world.json", "weather.json"].contains(&rest) => (disk::read(mm.world.folder.join(rest))?, "application/json"),
            table if TABLES.iter().any(|(name, ..)| *name == table) => (mm.world.part(table, number(parts.first())?, number(parts.get(1))?)?, BYTES),
            "mesh" => (mm.world_mesh(number(parts.first())?)?, BYTES),
            "layer" if ["nav", "solid"].contains(&first) => (mm.world_layer(first, number(parts.get(1))?, number(parts.get(2))?)?, BYTES),
            "tex" if is_texture(first) => (ask("tex", json!({"hash": first, "most": number::<u64>(parts.get(1))?.min(4096), "raw": parts.get(2) == Some(&"1")}))?, BYTES),
            "texs" if pattern!(r"^[0-9a-f]{1,16}\.\d{2,4}(\.1)?(-[0-9a-f]{1,16}\.\d{2,4}(\.1)?){0,63}$").is_match(rest) => {
                let all = rest.split('-').map(|one| {
                    let one: Vec<&str> = one.split('.').collect();
                    Ok(json!([one[0], number::<u64>(one.get(1))?.min(4096), one.len() == 3]))
                }).collect::<Result<Vec<_>>>()?;
                (ask("texs", json!({"all": all}))?, BYTES)
            }
            "png" if is_texture(first) => (ask("save", json!({"hash": first, "kind": "png"}))?, "image/png"),
            "garment" => (match first.parse() { Ok(colour) => mm.dressed(later, colour)?, Err(_) => mm.dressed(rest, 0)? }, GLB),
            "person" => (ask("person", json!({"name": later, "outfit": number::<u64>(Some(&first))?}))?, GLB),
            "motion" if pattern!(r"\.[a-z]cd$").is_match(later) => (ask("motion", json!({"path": later, "clips": [first]}))?, BYTES),
            "model" => (ask("glb", json!({"path": self.model(rest)?}))?, GLB),
            // live/worn/<percent>/<path>: a weapon that is not new
            "worn" => (ask("glb", json!({"path": self.model(later)?, "worn": number::<u64>(Some(&first))?.min(100)}))?, GLB),
            // live/built/<percent>/<1: no other parts>/<slot=part,…>/<path>: a weapon with chosen parts
            "built" if parts.len() > 3 => {
                let [worn, only, chosen, path] = rest.splitn(4, '/').collect::<Vec<_>>().try_into().map_err(|_| anyhow!("There is nothing here."))?;
                (ask("glb", json!({"path": self.model(path)?, "worn": number::<u64>(Some(&worn))?.min(100), "only": only == "1", "parts": nyxara_manager::app::collecting::fitted(chosen)?}))?, GLB)
            }
            "sound" => {
                let data = ask("sound", json!({"path": self.item(later)?.path, "at": number::<u64>(Some(&first))?}))?;
                let kind = if data.starts_with(b"OggS") { "audio/ogg" } else { "audio/wav" };
                (data, kind)
            }
            _ => bail!("There is nothing here."),
        })
    }

    pub(super) fn model(&self, path: &str) -> Result<String> {
        let known = self.files.items.lock().get(path).cloned();
        let item = known.map_or_else(|| self.manager.file_at(path), |item| Ok(Some(item)))?;
        item.filter(|item| MODELS.contains(&item.kind.as_str())).map(|item| item.path).ok_or_else(|| anyhow!("That is not a model."))
    }
}
