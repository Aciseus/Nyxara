//! The textures of the game by the hashes that models have for them, from all texture stores in its folder. Pictures
//! that are made for a model from several textures are kept here too, under a hash of their own.

use nyxara_core::context::files_in;
use nyxara_core::error::{ensure, Result};
use nyxara_core::resource::Cursor;
use nyxara_formats::model::Drawable;
use nyxara_formats::picture::quick_png;
use nyxara_formats::texture::Texture;
use nyxara_formats::ttpf::{Entry, Store};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

/// Made pictures are kept until they have more bytes than this together.
const MOST_MADE: usize = 400 << 20;

#[derive(Default)]
pub struct Stores {
    stores: Vec<Store>,
    /// The store of each texture, and its number there.
    places: HashMap<u64, (usize, usize)>,
    /// Hashes of textures that are the same as others, which are the ones in the stores.
    same: HashMap<u64, u64>,
    /// Every picture that was asked for. Some textures have none.
    pictures: HashMap<u64, Option<Vec<u8>>>,
    /// The hashes and the bytes of the pictures that were made, the oldest first.
    made: VecDeque<(u64, usize)>,
    /// Whether models are for looking at only. Their shapes may be split then. A file that may be put back into the game
    /// has to keep the shapes as they are.
    pub viewing: bool,
}

impl Stores {
    /// Reads the tables of all stores of a game. If several have a texture, the first one counts.
    pub fn open(game: &Path) -> Stores {
        let packs = std::fs::read_dir(game.join("pack")).into_iter().flatten().flatten().map(|pack| pack.path());
        let mut files: Vec<_> = packs.chain([game.to_path_buf()]).flat_map(|folder| files_in(&folder.join("data/ttdb"), true).unwrap_or_default()).collect();
        files.retain(|file| file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("ttpf")));
        files.sort();
        let mut all = Stores::default();
        for file in files {
            match Store::open(&file) {
                Ok(store) => {
                    for (number, texture) in store.textures.iter().enumerate() {
                        all.places.entry(texture.hash).or_insert((all.stores.len(), number));
                    }
                    all.stores.push(store);
                }
                Err(error) => eprintln!("{}: {error:#}", file.display()),
            }
        }
        all
    }

    /// Adds a list of textures that are the same as others: `EDUP`, how many, and for each its hash and the hash of the
    /// one that is stored.
    pub fn duplicates(&mut self, list: &[u8]) -> Result<()> {
        let mut list = Cursor { bytes: list, at: 0 };
        ensure!(list.take(4)? == b"EDUP", "this is no list of textures that are the same");
        let count = list.get::<u32>()? as usize;
        self.same.extend(list.list::<[u64; 2]>(count)?.into_iter().map(|[hash, stored]| (hash, stored)));
        Ok(())
    }

    /// The hash that a texture has in the stores.
    fn stored(&self, hash: u64) -> u64 {
        match self.same.get(&hash) {
            Some(stored) if !self.places.contains_key(&hash) => *stored,
            _ => hash,
        }
    }

    fn place(&self, hash: u64) -> Option<(&Store, &Entry)> {
        let (store, number) = self.places.get(&self.stored(hash))?;
        let store = &self.stores[*store];
        Some((store, &store.textures[*number]))
    }

    /// Whether a store has this texture.
    pub fn holds(&self, hash: u64) -> bool {
        self.place(hash).is_some()
    }

    /// Whether a texture is a picture of colours and no map: its format says that its numbers are those of a screen.
    pub fn colours(&self, hash: u64) -> bool {
        self.place(hash).is_some_and(|(_, entry)| nyxara_formats::texture::is_srgb(entry.dxgi))
    }

    pub fn find(&self, hash: u64) -> Option<Texture> {
        let (store, entry) = self.place(hash)?;
        store.read(entry).ok().filter(|texture| texture.depth == 1)
    }

    /// Width, height, format, number of levels, the store's file, and how many bytes the texture takes there.
    pub fn describe(&self, hash: u64) -> Option<(u32, u32, String, u32, &Path, u64)> {
        let (store, entry) = self.place(hash)?;
        let format = match entry.dxgi {
            27..=32 => "RGBA8".into(),
            60..=63 => "R8".into(),
            94..=96 => "BC6H".into(),
            97..=99 => "BC7".into(),
            // BC1 to BC5 have three each
            block @ 70..=84 => format!("BC{}", (block - 67) / 3),
            other => format!("DXGI {other}"),
        };
        Some((entry.width, entry.height, format, entry.levels, &store.path, store.place(entry).map_or(0, |place| place.1)))
    }

    /// All textures of all stores, those with the same hash once: the hash, its entry and the store's file.
    pub fn all(&self) -> impl Iterator<Item = (u64, &Entry, &Store)> {
        let places = &self.places;
        self.stores.iter().enumerate().flat_map(move |(number, store)| store.textures.iter().enumerate()
            .filter(move |(at, texture)| places.get(&texture.hash) == Some(&(number, *at))).map(move |(_, texture)| (texture.hash, texture, store)))
    }

    /// Textures that are the same as another one: their hashes and that of the one that is stored.
    pub fn twins(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.same.iter().map(|(&hash, &stored)| (hash, stored))
    }

    pub fn files(&self) -> &[Store] {
        &self.stores
    }

    /// The number of the level that is shown, and for each channel of it the least, the most and the middle.
    pub fn numbers(&self, hash: u64) -> Option<(u32, Vec<[f32; 3]>)> {
        let (store, entry) = self.place(hash)?;
        store.shown(entry).ok().map(|(picture, level)| (level, picture.numbers()))
    }

    /// `quick` makes the file fast, not small.
    fn make_png(&self, hash: u64, quick: bool) -> Option<Vec<u8>> {
        let (store, entry) = self.place(hash)?;
        if quick && !light(entry.dxgi) {
            let made = store.read(entry).and_then(|texture| texture.picture()).and_then(|picture| quick_png(picture.width, picture.height, &picture.rgba()));
            if let Ok(png) = made { return Some(png); }
        }
        let smaller = || store.shown(entry).and_then(|(picture, _)| picture.png(picture.pixel.channels()));
        store.read(entry).and_then(|texture| if light(entry.dxgi) { smaller() } else { texture.png() }).or_else(|_| smaller()).inspect_err(|error| eprintln!("texture {hash:016x}: {error:#}")).ok()
    }

    /// The picture of a texture, or a made one, as a PNG file.
    pub fn png(&mut self, hash: u64) -> Option<Vec<u8>> {
        // the same picture for all textures that are the same
        let hash = self.stored(hash);
        if !self.pictures.contains_key(&hash) {
            let picture = self.make_png(hash, false);
            self.pictures.insert(hash, picture);
        }
        self.pictures[&hash].clone()
    }

    /// Makes the pictures that these drawables need, several at a time, so that `png` has them. Those of the relief are as many as
    /// all the others: where models are only looked at, they are made fast.
    pub fn ready(&mut self, drawables: &[Drawable]) {
        let named = drawables.iter().flat_map(|drawable| [&drawable.diffuse, &drawable.bump, &drawable.shine]).flatten().flatten();
        let missing: HashSet<u64> = named.map(|hash| self.stored(*hash)).filter(|hash| self.places.contains_key(hash) && !self.pictures.contains_key(hash)).collect();
        let relief: HashSet<u64> = drawables.iter().filter(|_| self.viewing).flat_map(|drawable| &drawable.bump).flatten().map(|hash| self.stored(*hash)).collect();
        let made: Vec<_> = missing.into_par_iter().map(|hash| (hash, self.make_png(hash, relief.contains(&hash)))).collect();
        self.pictures.extend(made);
    }

    /// The width, the height and the colours of a texture's largest level, and whether they are sRGB.
    pub fn pixels(&self, hash: u64) -> Option<(u32, u32, Vec<u8>, bool)> {
        let (store, entry) = self.place(hash).filter(|(_, entry)| entry.pictures == 1)?;
        let picture = store.shown(entry).inspect_err(|error| eprintln!("texture {hash:016x}: {error:#}")).ok()?.0;
        Some((picture.width, picture.height, picture.rgba(), nyxara_formats::texture::is_srgb(entry.dxgi)))
    }

    /// The colours of each picture of a texture that has several, with their width and height.
    pub fn slices(&self, hash: u64) -> Option<(usize, usize, Vec<Vec<u8>>)> {
        let (store, entry) = self.place(hash)?;
        let read = || -> Result<_> {
            let texture = store.read(entry)?;
            let slices = texture.pictures()?.into_iter().map(|levels| {
                let first = levels.into_iter().next().unwrap_or_default();
                Ok(nyxara_formats::texture::decode(texture.format.dds, texture.width, texture.height, first)?.rgba())
            }).collect::<Result<Vec<_>>>()?;
            Ok((texture.width as usize, texture.height as usize, slices))
        };
        read().inspect_err(|error| eprintln!("texture {hash:016x}: {error:#}")).ok()
    }

    /// Keeps a made picture under a hash that no store has. It is needed until its model is written, which is soon, so
    /// if there are many, the oldest go.
    pub fn make(&mut self, hash: u64, png: Vec<u8>) {
        self.made.push_back((hash, png.len()));
        self.pictures.insert(hash, Some(png));
        let mut bytes: usize = self.made.iter().map(|made| made.1).sum();
        while bytes > MOST_MADE && self.made.len() > 1 {
            let (oldest, size) = self.made.pop_front().unwrap_or_default();
            self.pictures.remove(&oldest);
            bytes -= size;
        }
    }

    /// Whether this is a picture that was made.
    pub fn made(&self, hash: u64) -> bool {
        !self.holds(hash) && matches!(self.pictures.get(&hash), Some(Some(_)))
    }
}

/// Whether this format is for light, which can be brighter than a screen.
fn light(dxgi: u32) -> bool {
    matches!(dxgi, 2 | 10 | 26 | 41 | 54 | 94..=96)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::textures::stores::*;

    #[test]
    fn textures_that_are_the_same() {
        let mut stores = Stores::default();
        stores.places.insert(5, (0, 0));
        let list = [&b"EDUP\x02\0\0\0"[..], &[7u64, 5, 5, 9].map(u64::to_le_bytes).concat()].concat();
        stores.duplicates(&list).unwrap();
        // one that is in a store is itself
        assert_eq!([7, 5, 3].map(|hash| stores.stored(hash)), [5, 5, 3]);
        assert!(stores.duplicates(&list[..30]).is_err() && stores.duplicates(b"PUDE\0\0\0\0").is_err());
    }

    #[test]
    fn old_made_pictures_go() {
        let mut stores = Stores::default();
        stores.make(1, vec![1; 10]);
        assert!(stores.made(1) && !stores.made(2) && stores.png(2).is_none() && !stores.made(2));
        stores.make(2, vec![2; MOST_MADE]);
        assert!(!stores.made(1) && stores.made(2) && stores.png(2).is_some_and(|png| png.len() == MOST_MADE));
    }
}
