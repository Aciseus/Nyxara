//! What a model gets its looks from besides its own file: the game's texture stores, the kits and outfits of its
//! people, the colours of its vehicles. Each takes a while to open, so it is opened once and kept.

use nyxara_core::error::{Context, Result};
use nyxara_core::{hash::name64, rpf::Archive};
use nyxara_core::{safe, Ctx};
use nyxara_formats::model::{self, Drawable, Extras};
use nyxara_formats::pso::Words;
use nyxara_formats::stores::Stores;
use nyxara_formats::wardrobe::{Part, Wardrobe};
use nyxara_formats::{lettering, obj, surface, vehicle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The file that a model was read from.
pub struct Source<'a> {
    pub contents: &'a [u8],
    /// The length of its first block.
    pub first: usize,
    /// How many of the model's drawables are from it, the others being added ones, such as wheels.
    pub own: usize,
}

/// The texture stores in the game's folder, and which textures the game takes for others that are the same: the
/// archives of textures have a list of these.
pub fn open_stores(ctx: &Ctx, game: &Path) -> Stores {
    let list = name64(&format!("ttdb/globalduplicates{}", ctx.exe.platform.ext("tdup")));
    let mut stores = Stores::open(game);
    let packs = nyxara_core::context::files_in(&game.join("pack"), true).unwrap_or_default();
    for file in [game.join("textures.rpf")].into_iter().chain(packs).filter(|file| nyxara_core::context::is_rpf(file)) {
        let Ok(archive) = Archive::open(&ctx.exe, &file) else { continue };
        let Some(entry) = archive.entries.iter().find(|entry| entry.name == list) else { continue };
        if let Err(error) = archive.read(&ctx.exe, entry).and_then(|contents| stores.duplicates(&contents)) {
            eprintln!("{}: the list of textures that are the same: {error:#}", file.display());
        }
    }
    stores
}

static STORES: Mutex<Option<Stores>> = Mutex::new(None);

/// Does something with the stores, one caller at a time.
pub fn with_stores<T>(ctx: &Ctx, game: &Path, work: impl FnOnce(&mut Stores) -> T) -> T {
    let mut stores = STORES.lock().unwrap_or_else(|broken| broken.into_inner());
    work(stores.get_or_insert_with(|| open_stores(ctx, game)))
}

fn kits_path(game: &Path, ending: &str) -> PathBuf {
    game.join(format!("packs.rpf/packs/base/data/character_kits_streamed{ending}"))
}

/// The kits that people's parts and their colours are in.
pub fn kits(ctx: &Ctx, game: &Path) -> Option<Arc<Vec<u8>>> {
    static KITS: OnceLock<Option<Arc<Vec<u8>>>> = OnceLock::new();
    let read = || {
        let contents = ctx.read(&kits_path(game, &ctx.exe.platform.ext("mt")).to_string_lossy());
        contents.map(Arc::new).inspect_err(|error| eprintln!("the kits could not be read, so skin has no colour of its own: {error:#}")).ok()
    };
    KITS.get_or_init(read).clone()
}

pub fn wardrobe(ctx: &Ctx, game: &Path) -> &'static Wardrobe {
    static WARDROBE: OnceLock<Wardrobe> = OnceLock::new();
    WARDROBE.get_or_init(|| Wardrobe::open(ctx, game).unwrap_or_else(|error| {
        eprintln!("the outfits could not be read: {error:#}");
        Wardrobe::default()
    }))
}

/// How the first of the game's people who has this part wears it.
pub fn worn(ctx: &Ctx, game: &Path, part: &str) -> Option<Part> {
    wardrobe(ctx, game).parts.get(&name64(model::part_stem(part))).copied()
}

/// The last part of a file's path, for a name in a model.
pub fn plain(name: &str) -> String {
    safe(name.rsplit('/').next().unwrap_or(name))
}

/// The drawables as a glTF file with their textures, and with the colours that only the game's folder tells.
pub fn glb(ctx: &Ctx, game: Option<&Path>, name: &str, drawables: Vec<Drawable>, words: Words, source: Option<Source>) -> Result<Vec<u8>> {
    glb_with(ctx, game, name, drawables, words, source, &Extras::default())
}

/// The same with more in it, for other programs: Nyxara's own window needs none of that.
pub fn glb_with(ctx: &Ctx, game: Option<&Path>, name: &str, mut drawables: Vec<Drawable>, words: Words, source: Option<Source>, extras: &Extras) -> Result<Vec<u8>> {
    // some bones are known by their hash only
    for bone in drawables.iter_mut().flat_map(|drawable| &mut drawable.bones) {
        if bone.name.is_empty() {
            bone.name = words(bone.hash).unwrap_or_default();
        }
    }
    painted(ctx, game, name, &mut drawables, source, |drawables, png| model::glb_with(&safe(name), drawables, png, extras)).with_context(|| format!("making a glTF file of {name}"))
}

/// The same as OBJ: its files by their names.
pub fn obj(ctx: &Ctx, game: Option<&Path>, name: &str, mut drawables: Vec<Drawable>, source: Option<Source>) -> Vec<(String, Vec<u8>)> {
    painted(ctx, game, name, &mut drawables, source, |drawables, png| obj::files(name, drawables, png))
}

/// Gives the drawables their looks, and then what makes a file of them, with a way to get their pictures.
fn painted<T>(ctx: &Ctx, game: Option<&Path>, name: &str, drawables: &mut [Drawable], source: Option<Source>, make: impl FnOnce(&[Drawable], &mut dyn FnMut(u64) -> Option<Vec<u8>>) -> T) -> T {
    let Some(game) = game else { return make(drawables, &mut |_| None) };
    with_stores(ctx, game, |stores| {
        if let Some(Source { contents, first, own }) = source {
            surface::finish(ctx, game, &mut drawables[..own], contents, first, name, None, stores);
            vehicle::paint(&ctx.exe, game, name, contents, first, &mut drawables[..own], stores);
            lettering::write(&mut drawables[..own], contents, first, stores);
        }
        stores.ready(drawables);
        make(drawables, &mut |texture| stores.png(texture))
    })
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::looks::*;

    #[test]
    fn the_kits_are_in_the_games_folder_even_if_it_has_no_name() {
        for (game, path) in [("", "packs.rpf/packs"), ("../game", "../game/packs.rpf/packs"), ("/g", "/g/packs.rpf/packs")] {
            let kits = kits_path(Path::new(game), ".zmt").to_string_lossy().replace('\\', "/");
            assert_eq!(kits, format!("{path}/base/data/character_kits_streamed.zmt"));
        }
    }
}
