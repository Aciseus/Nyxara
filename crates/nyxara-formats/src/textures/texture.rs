//! Textures: the pictures of the game in the form its graphics card takes them, from texture dictionaries (`.ztd`) and
//! texture stores (`ttpf.rs`).
//!
//! A texture has levels, each half as wide and high as the one before. A level's elements, pixels or blocks of 4 x 4
//! pixels, are not in rows but in tiles; which way depends on the platform (`platform.rs` in the core).
//!
//! A dictionary is a resource with two lists: the hashes of the names (address 0x20, number 0x28) and the addresses of
//! the textures (0x30, 0x38). A texture has at +0x08 its number of elements, +0x0C the bytes of one, +0x18 where they
//! are, +0x30 its name, +0x38 width, height and depth, +0x3E its sort, +0x3F its format, +0x40 how its tiles are laid
//! out, +0x42 the number of its levels.

use bcpack::pixels::{blocks_to_rgba, mode_from_dxgi};
use block_compression::decode::decode_block_bc6h_float;
use block_compression::encode::{compress_rgba16, compress_rgba8};
use block_compression::{BC6HSettings, BC7Settings, CompressionVariant};
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::platform::{Format, Place, Platform, Tiling};
use nyxara_core::resource::{half, values, Resource};
use nyxara_formats::convert::NotRead;
use nyxara_formats::dds::Dds;
use nyxara_formats::picture::{Picture, Pixel};
use std::ops::Range;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    /// One picture, or several of the same size.
    Flat,
    /// Six pictures for the sides of a cube, or several such cubes.
    Cube,
    /// Layers of a body.
    Volume,
}

#[derive(Clone)]
pub struct Texture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// How many pictures or layers.
    pub depth: u32,
    pub sort: Sort,
    pub levels: u32,
    pub format: Format,
    /// How its tiles are laid out, by the platform's number for it.
    pub tiles: u8,
    pub platform: &'static Platform,
    /// All levels, as they are stored.
    pub data: Vec<u8>,
    /// Where `data` was in the file.
    pub at: usize,
}

/// The textures of a dictionary with a first block of `first` bytes.
pub fn dictionary(platform: &'static Platform, contents: &[u8], first: usize) -> Result<Vec<Texture>> {
    let file = Resource::new(contents, first);
    let count = file.get::<u16>(0x38)? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    ensure!(file.get::<u16>(0x28)? as usize == count, "the dictionary has not as many names as textures");
    let heads = file.pointers(file.target(0x30)?, count)?;
    heads.into_iter().enumerate().map(|(number, head)| {
        let head = head.context("a texture is missing")?;
        let [width, height, depth] = file.get::<[u16; 3]>(head + 0x38)?.map(u32::from);
        let [sort, format, tiles, _, levels] = file.get::<[u8; 5]>(head + 0x3E)?;
        let size = file.get::<u32>(head + 8)? as usize * (file.get::<u16>(head + 0xC)? & 0xFFF) as usize;
        let at = file.target(head + 0x18).with_context(|| format!("texture {number} has no pixels"))?;
        ensure!(at >= first, "the pixels of texture {number} are not in the second block");
        let name = match file.pointer(head + 0x30)? {
            Some(at) => contents[(at + 8).min(contents.len())..].split(|byte| *byte == 0).next().map(|name| String::from_utf8_lossy(name).into_owned()).unwrap_or_default(),
            None => String::new(),
        };
        let name = if name.is_empty() { format!("0x{:08x}", file.get::<u32>(file.target(0x20)? + 4 * number)?) } else { name };
        let sort = match sort {
            2 => Sort::Cube,
            3 => Sort::Volume,
            _ => Sort::Flat,
        };
        let data = file.part(at, size).with_context(|| format!("the pixels of {name}"))?.to_vec();
        Ok(Texture { name, width, height, depth: depth.max(1), sort, levels: levels.max(1).into(), format: (platform.picture)(format), tiles, platform, data, at })
    }).collect()
}

/// A tile: its size in elements, and where in it each of its elements is, in the order they are stored.
struct Tile {
    wide: usize,
    places: Vec<(usize, usize)>,
}

impl Tile {
    /// From the letters that say of each bit of an element's number, the lowest first, which coordinate it belongs to.
    fn new(pattern: &str) -> Tile {
        let coordinate = |number: usize, letter: char| {
            let bits = pattern.chars().enumerate().filter(|(_, other)| *other == letter);
            bits.enumerate().fold(0, |all, (to, (from, _))| all | (number >> from & 1) << to)
        };
        Tile { wide: 1 << pattern.matches('x').count(), places: (0..1 << pattern.len()).map(|number| (coordinate(number, 'x'), coordinate(number, 'y'))).collect() }
    }

    fn high(&self) -> usize {
        self.places.len() / self.wide
    }

    /// Goes through the elements of a level: `each` gets the number of an element as it is stored, and in rows.
    fn elements(&self, place: &Place, mut each: impl FnMut(usize, usize)) {
        let [[left, top], [wide, high]] = [place.start, place.size].map(|pair| pair.map(|number| number as usize));
        let across = place.tiles[0] as usize / self.wide;
        let tiles = across * (place.tiles[1] as usize / self.high());
        for tile in 0..tiles {
            let (x0, y0) = (tile % across * self.wide, tile / across * self.high());
            for (number, (x, y)) in self.places.iter().enumerate() {
                let (Some(x), Some(y)) = ((x0 + x).checked_sub(left), (y0 + y).checked_sub(top)) else { continue };
                if x < wide && y < high {
                    each(tile * self.places.len() + number, y * wide + x);
                }
            }
        }
    }
}

/// How a texture's levels are stored.
pub struct Layout {
    tile: Tile,
    pub levels: Vec<Place>,
    /// The bytes of an element, and of all levels.
    pub element: usize,
    pub total: u64,
}

impl Layout {
    /// The number of the largest level that lies in these parts of the data, and its elements in rows.
    pub fn largest(&self, data: &[u8], good: &[Range<usize>]) -> Option<(usize, Vec<u8>)> {
        let whole = |place: &Place| good.iter().any(|part| part.start as u64 <= place.at && place.at + place.bytes <= part.end as u64);
        let (number, place) = self.levels.iter().enumerate().find(|(_, place)| whole(place))?;
        Some((number, self.read(data, place).ok()?))
    }

    fn level<'a>(&self, data: &'a [u8], place: &Place) -> Result<&'a [u8]> {
        data.get(place.at as usize..(place.at + place.bytes) as usize).context("a level behind the end of the texture")
    }

    /// The elements of a level in rows.
    fn read(&self, data: &[u8], place: &Place) -> Result<Vec<u8>> {
        let stored = self.level(data, place)?;
        let mut rows = vec![0; place.size[0] as usize * place.size[1] as usize * self.element];
        self.tile.elements(place, |from, to| rows[to * self.element..][..self.element].copy_from_slice(&stored[from * self.element..][..self.element]));
        Ok(rows)
    }

    /// Puts the elements of a level into its tiles. The other levels in these stay as they are.
    fn write(&self, data: &mut [u8], place: &Place, rows: &[u8]) {
        let stored = &mut data[place.at as usize..(place.at + place.bytes) as usize];
        self.tile.elements(place, |to, from| stored[to * self.element..][..self.element].copy_from_slice(&rows[from * self.element..][..self.element]));
    }
}

impl Texture {
    /// How its tiles are laid out, their pattern, and the bytes of an element.
    pub fn tiling(&self) -> Result<(&'static Tiling, &'static str, usize)> {
        let Format { dds: dxgi, element: bytes, blocks: block } = self.format;
        let tiling = (self.platform.tiles)(self.tiles).with_context(|| format!("tiles laid out in way {} are not known", self.tiles))?;
        let element = bytes.with_context(|| format!("the format {} is not known", format_name(dxgi)))?;
        let pattern = (tiling.order)(element, block).with_context(|| format!("it is not known how the tiles of the format {} are laid out", format_name(dxgi)))?;
        Ok((tiling, pattern, element))
    }

    /// How one picture of this size and format is stored, its data not looked at.
    pub fn layout(&self) -> Result<Layout> {
        let (tiling, pattern, element) = self.tiling()?;
        let levels = (tiling.levels)(pattern, element as u64, if self.format.blocks { 4 } else { 1 }, self.width, self.height, self.levels);
        let (levels, total) = levels.context("textures with levels like these are not known")?;
        Ok(Layout { tile: Tile::new(pattern), levels, element, total })
    }

    /// The same for the data that is there: it must have exactly the bytes that the levels take.
    fn checked(&self) -> Result<Layout> {
        if self.depth != 1 {
            return Err(nyxara_core::error::Error::new(NotRead("textures of several pictures")).context(format!("{} has {} pictures", self.name, self.depth)));
        }
        let layout = self.layout()?;
        ensure!(layout.total == self.data.len() as u64, "the levels take {} bytes, and there are {}", layout.total, self.data.len());
        Ok(layout)
    }

    /// The elements of each level in rows, the largest first.
    pub fn all_levels(&self) -> Result<Vec<Vec<u8>>> {
        let layout = self.checked()?;
        layout.levels.iter().map(|place| layout.read(&self.data, place)).collect()
    }

    /// The elements of the largest level in rows.
    pub fn first_level(&self) -> Result<Vec<u8>> {
        let layout = self.checked()?;
        layout.read(&self.data, &layout.levels[0])
    }

    /// The levels of each picture.
    pub fn pictures(&self) -> Result<Vec<Vec<Vec<u8>>>> {
        if self.depth == 1 {
            return Ok(vec![self.all_levels()?]);
        }
        if self.sort == Sort::Volume {
            return self.volume();
        }
        // each has all its levels before the next one starts
        let (size, rest) = (self.data.len() / self.depth as usize, self.data.len() % self.depth as usize);
        ensure!(rest == 0 && size > 0, "{} bytes are no {} pictures of the same size", self.data.len(), self.depth);
        let one = |data: &[u8]| Texture { name: self.name.clone(), depth: 1, data: data.to_vec(), ..*self }.all_levels();
        self.data.chunks(size).map(one).collect()
    }

    /// The layers of a volume. Its tiles are cubes, and only for those of 8 x 8 x 8 pixels it is known how these lie in
    /// them: the bits of a pixel's number belong to x, z and y in turn.
    fn volume(&self) -> Result<Vec<Vec<Vec<u8>>>> {
        const BYTES: usize = 8;
        if self.levels != 1 || self.format.element != Some(BYTES) || self.format.blocks {
            return Err(nyxara_core::error::Error::new(NotRead("volume textures")).context(format!("{}: {} layers with {} levels in the format {}", self.name, self.depth, self.levels, format_name(self.format.dds))));
        }
        let [wide, high, deep] = [self.width, self.height, self.depth].map(|side| side as usize);
        let [across, down, back] = [wide, high, deep].map(|side| side.div_ceil(8));
        ensure!(self.data.len() == across * down * back * 512 * BYTES, "{} bytes are no volume of {wide} x {high} x {deep}", self.data.len());
        // three bits, each three places from the next
        let spread = |number: usize| (number & 1) | (number & 2) << 2 | (number & 4) << 4;
        let layer = |z: usize| {
            let mut rows = Vec::with_capacity(wide * high * BYTES);
            for (x, y) in (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))) {
                let tile = (z / 8 * down + y / 8) * across + x / 8;
                let at = tile * 512 + (spread(x) | spread(z) << 1 | spread(y) << 2);
                rows.extend_from_slice(&self.data[at * BYTES..][..BYTES]);
            }
            vec![rows]
        };
        Ok((0..deep).map(layer).collect())
    }

    /// The largest level as a picture.
    pub fn picture(&self) -> Result<Picture> {
        decode(self.format.dds, self.width, self.height, self.first_level()?)
    }

    /// The largest level as a PNG file that has every bit of it.
    pub fn png(&self) -> Result<Vec<u8>> {
        self.picture()?.png(self.channels())
    }

    /// How many channels a PNG file of it needs.
    fn channels(&self) -> usize {
        match self.format.dds {
            53..=57 | 61 | 65 => 1,
            34 | 49 => 3,
            _ => 4,
        }
    }

    /// Whether its colours are stored brighter than they are, as screens and PNG files have them.
    pub fn is_srgb(&self) -> bool {
        is_srgb(self.format.dds)
    }

    /// Puts a picture into the texture's place in its file, all levels made from it, and says whether that changed
    /// anything. What the picture does not change keeps its bytes: compressing a block again would make it worse.
    pub fn replace(&self, contents: &mut [u8], picture: &Picture) -> Result<bool> {
        ensure!(
            (picture.width, picture.height) == (self.width, self.height),
            "the picture has {} x {} pixels, but {} has {} x {}", picture.width, picture.height, self.name, self.width, self.height
        );
        let layout = self.checked()?;
        let stored = self.all_levels()?;
        let old = decode(self.format.dds, self.width, self.height, stored[0].clone()).ok();
        let mut picture = picture.clone();
        // the texture has 8 bits only, so the others cannot be a change
        if picture.pixel == Pixel::Rgba16 && old.as_ref().is_some_and(|old| old.pixel == Pixel::Rgba8) {
            picture = Picture { pixel: Pixel::Rgba8, bytes: picture.rgba(), ..picture };
        }
        let size = picture.pixel.bytes();
        let mut changed: Vec<bool> = match old.filter(|old| old.pixel == picture.pixel) {
            Some(old) => old.bytes.chunks_exact(size).zip(picture.bytes.chunks_exact(size)).map(|(old, new)| old != new).collect(),
            None => vec![true; picture.bytes.len() / size],
        };
        if !changed.contains(&true) {
            return Ok(false);
        }

        let side = if self.format.blocks { 4 } else { 1 };
        let data = &mut contents[self.at..self.at + self.data.len()];
        for (level, place) in layout.levels.iter().enumerate() {
            if level > 0 {
                changed = halved(&changed, picture.width as usize, picture.height as usize);
                picture = picture.halved();
            }
            let (wide, high) = (picture.width as usize, picture.height as usize);
            let mut rows = encode(self.format.dds, &picture)?;
            let old = &stored[level];
            ensure!(rows.len() == old.len(), "level {level} has {} bytes, and there is room for {}", rows.len(), old.len());
            for (number, element) in rows.chunks_exact_mut(layout.element).enumerate() {
                let (x, y) = (number % place.size[0] as usize * side, number / place.size[0] as usize * side);
                let mut pixels = (y..(y + side).min(high)).flat_map(|y| (x..(x + side).min(wide)).map(move |x| y * wide + x));
                if !pixels.any(|pixel| changed[pixel]) {
                    element.copy_from_slice(&old[number * layout.element..][..layout.element]);
                }
            }
            layout.write(data, place, &rows);
        }
        Ok(true)
    }

    /// Puts levels into the texture's place in its file as they are, and says whether that changed anything. If there
    /// are fewer than the texture has, the others are made from the last one.
    pub fn replace_levels(&self, contents: &mut [u8], levels: &[Vec<u8>]) -> Result<bool> {
        let layout = self.checked()?;
        let data = &mut contents[self.at..self.at + self.data.len()];
        let size = |level: usize| ((self.width >> level).max(1), (self.height >> level).max(1));
        let mut made: Option<Picture> = None;
        for (level, place) in layout.levels.iter().enumerate() {
            if let Some(rows) = levels.get(level) {
                layout.write(data, place, rows);
                continue;
            }
            let mut smaller = || -> Result<(Picture, Vec<u8>)> {
                let larger = match made.take() {
                    Some(picture) => picture,
                    None => {
                        let last = levels.last().context("no level is given")?;
                        let (width, height) = size(levels.len() - 1);
                        decode(self.format.dds, width, height, last.clone())?
                    }
                };
                let picture = larger.halved();
                let rows = encode(self.format.dds, &picture)?;
                Ok((picture, rows))
            };
            let (picture, rows) = smaller().with_context(|| format!("{} has {} levels, only {} are given, and the others cannot be made in the format {}", self.name, self.levels, levels.len(), format_name(self.format.dds)))?;
            layout.write(data, place, &rows);
            made = Some(picture);
        }
        Ok(data[..] != self.data[..])
    }
}

/// Which pixels of a picture with half the width and height are made from any of these.
fn halved(changed: &[bool], wide: usize, high: usize) -> Vec<bool> {
    let row = |y: usize| &changed[y.min(high - 1) * wide..][..wide];
    let mut out = Vec::with_capacity((wide / 2).max(1) * (high / 2).max(1));
    for y in 0..(high / 2).max(1) {
        let (upper, lower) = (row(2 * y), row(2 * y + 1));
        out.extend((0..(wide / 2).max(1)).map(|x| (2 * x, (2 * x + 1).min(wide - 1))).map(|(left, right)| upper[left] || upper[right] || lower[left] || lower[right]));
    }
    out
}

/// A file that a texture is made from.
pub enum Given {
    Png(Picture),
    Dds(Vec<u8>),
}

impl Given {
    /// Whether a file with this name can be one. The name without the ending is the texture's.
    pub fn stem(name: &str) -> Option<&str> {
        name.rsplit_once('.').filter(|(_, ending)| ["png", "dds"].iter().any(|known| ending.eq_ignore_ascii_case(known))).map(|(stem, _)| stem)
    }

    pub fn open(path: &Path) -> Result<Given> {
        let read = || {
            let file = std::fs::read(path)?;
            Ok::<_, nyxara_core::error::Error>(if path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("dds")) { Given::Dds(file) } else { Given::Png(Picture::read(&file)?) })
        };
        read().with_context(|| format!("reading {}", path.display()))
    }

    /// The width and height.
    pub fn size(&self) -> Result<(u32, u32)> {
        match self {
            Given::Png(picture) => Ok((picture.width, picture.height)),
            Given::Dds(file) => Dds::read(file).map(|dds| (dds.width, dds.height)),
        }
    }

    /// Puts it into the texture's place in its file, and says whether that changed anything.
    pub fn put(&self, texture: &Texture, contents: &mut [u8]) -> Result<bool> {
        match self {
            Given::Png(picture) => texture.replace(contents, picture),
            Given::Dds(file) => texture.replace_levels(contents, &Dds::read(file)?.levels_for(texture)?),
        }
    }
}

/// The elements of a level as pixels. Channels that the format does not have are black, alpha is full.
pub fn is_srgb(dxgi: u32) -> bool {
    linear(dxgi) != dxgi
}

pub fn decode(dxgi: u32, width: u32, height: u32, level: Vec<u8>) -> Result<Picture> {
    let each = |bytes: usize, pixel: &dyn Fn(&[u8]) -> [u8; 4]| level.chunks_exact(bytes).flat_map(pixel).collect::<Vec<u8>>();
    let (pixel, bytes) = match dxgi {
        11 => (Pixel::Rgba16, level),
        24 => {
            // 10 bits each and 2 for alpha: repeated below, so that the most stays the most
            let long = |number: u32| (number << 6 | number >> 4) as u16;
            let pixels = values::<u32>(&level).flat_map(|bits| [long(bits & 0x3FF), long(bits >> 10 & 0x3FF), long(bits >> 20 & 0x3FF), (bits >> 30) as u16 * 0x5555]);
            (Pixel::Rgba16, pixels.flat_map(u16::to_le_bytes).collect())
        }
        27..=32 => (Pixel::Rgba8, level),
        34 => (Pixel::Rgba16, level.chunks_exact(4).flat_map(|two| [two[0], two[1], two[2], two[3], 0, 0, 0xFF, 0xFF]).collect()),
        49 => (Pixel::Rgba8, each(2, &|two| [two[0], two[1], 0, 0xFF])),
        53..=57 => (Pixel::Grey16, level),
        61 | 65 => (Pixel::Rgba8, each(1, &|one| [one[0], one[0], one[0], 0xFF])),
        // 88, 92 and 93 have no alpha, only room for it
        87..=93 => (Pixel::Rgba8, each(4, &|bgra| [bgra[2], bgra[1], bgra[0], if matches!(dxgi, 88 | 92 | 93) { 0xFF } else { bgra[3] }])),
        _ => {
            let (mode, signed) = mode_from_dxgi(dxgi).with_context(|| format!("no PNG file can show the format {}", format_name(dxgi)))?;
            let [wide, high] = [width, height].map(|side| side as usize);
            (Pixel::Rgba8, blocks_to_rgba(mode, signed, &level, wide.div_ceil(4), high.div_ceil(4), wide, high)?)
        }
    };
    Ok(Picture { width, height, pixel, bytes })
}

/// The colours of a level as they are, which in formats for light go over 1: red, green, blue and alpha.
pub fn light(dxgi: u32, width: u32, height: u32, level: Vec<u8>) -> Result<Vec<[f32; 4]>> {
    let halves = |level: &[u8]| values::<u16>(level).map(half).collect::<Vec<f32>>();
    // 11, 11 and 10 bits without a sign: 5 for the power of two, the others are digits
    let short = |bits: u32, digits: u32| half(((bits & ((1 << (digits + 5)) - 1)) << (10 - digits)) as u16);
    Ok(match dxgi {
        2 => values::<[f32; 4]>(&level).collect(),
        10 => halves(&level).chunks_exact(4).map(|four| [four[0], four[1], four[2], four[3]]).collect(),
        26 => values::<u32>(&level).map(|bits| [short(bits, 6), short(bits >> 11, 6), short(bits >> 22, 5), 1.0]).collect(),
        34 => halves(&level).chunks_exact(2).map(|two| [two[0], two[1], 0.0, 1.0]).collect(),
        41 => values::<f32>(&level).map(|one| [one, one, one, 1.0]).collect(),
        54 => halves(&level).into_iter().map(|one| [one, one, one, 1.0]).collect(),
        94..=96 => {
            let [wide, high] = [width, height].map(|side| side as usize);
            let across = wide.div_ceil(4);
            ensure!(level.len() >= across * high.div_ceil(4) * 16, "a level of {} bytes for {wide} x {high} pixels", level.len());
            let mut out = vec![[0.0, 0.0, 0.0, 1.0]; wide * high];
            for (number, block) in level.chunks_exact(16).take(across * high.div_ceil(4)).enumerate() {
                let mut colours = [0f32; 48];
                decode_block_bc6h_float(block, &mut colours, 12, dxgi == 96);
                for (at, colour) in colours.chunks_exact(3).enumerate() {
                    let (x, y) = (number % across * 4 + at % 4, number / across * 4 + at / 4);
                    if x < wide && y < high { out[y * wide + x][..3].copy_from_slice(colour); }
                }
            }
            out
        }
        _ => {
            let picture = decode(dxgi, width, height, level)?;
            match picture.pixel {
                Pixel::Rgba8 => picture.bytes.chunks_exact(4).map(|four| std::array::from_fn(|at| f32::from(four[at]) / 255.0)).collect(),
                Pixel::Rgba16 => values::<[u16; 4]>(&picture.bytes).map(|four| four.map(|one| f32::from(one) / 65535.0)).collect(),
                Pixel::Grey16 => values::<u16>(&picture.bytes).map(|one| { let one = f32::from(one) / 65535.0; [one, one, one, 1.0] }).collect(),
            }
        }
    })
}

/// A level as a picture to look at. Light that is brighter than a screen is brought down, the brightest the most, so that nothing
/// is cut off. A file that is to go back into the game is made with `decode`, which changes nothing.
pub fn shown(dxgi: u32, width: u32, height: u32, level: Vec<u8>) -> Result<Picture> {
    if !matches!(dxgi, 2 | 10 | 26 | 41 | 54 | 94..=96) {
        return decode(dxgi, width, height, level);
    }
    let pixels = light(dxgi, width, height, level)?;
    let most = pixels.iter().flat_map(|pixel| &pixel[..3]).copied().filter(|one| one.is_finite()).fold(1f32, f32::max);
    let bright = |one: f32| {
        let one = if one.is_nan() { 0.0 } else { one.clamp(0.0, most) };
        let one = if most > 1.0 { one * (1.0 + one / (most * most)) / (1.0 + one) } else { one };
        let one = if one <= 0.003_130_8 { one * 12.92 } else { 1.055 * one.powf(1.0 / 2.4) - 0.055 };
        (one * 255.0).round() as u8
    };
    let bytes = pixels.iter().flat_map(|&[red, green, blue, alpha]| [bright(red), bright(green), bright(blue), (alpha.clamp(0.0, 1.0) * 255.0).round() as u8]).collect();
    Ok(Picture { width, height, pixel: Pixel::Rgba8, bytes })
}

/// The elements of a level from its pixels.
fn encode(dxgi: u32, picture: &Picture) -> Result<Vec<u8>> {
    let grey = picture.pixel == Pixel::Grey16;
    let short = || picture.rgba();
    let long = || -> Vec<[u16; 4]> {
        match picture.pixel {
            Pixel::Rgba8 => picture.bytes.chunks_exact(4).map(|pixel| std::array::from_fn(|channel| pixel[channel] as u16 * 0x101)).collect(),
            _ => values(&picture.bytes).collect(),
        }
    };
    let bytes = |numbers: &[u16]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    if grey {
        ensure!(matches!(dxgi, 53..=57), "a picture of 16 bits without colours does not go into the format {}", format_name(dxgi));
        return Ok(picture.bytes.clone());
    }
    Ok(match dxgi {
        11 => long().iter().flat_map(|pixel| bytes(pixel)).collect(),
        24 => long().iter().flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.map(u32::from);
            (red >> 6 | green >> 6 << 10 | blue >> 6 << 20 | alpha >> 14 << 30).to_le_bytes()
        }).collect(),
        27..=32 => short(),
        34 => long().iter().flat_map(|pixel| bytes(&pixel[..2])).collect(),
        49 => short().chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1]]).collect(),
        53..=57 => long().iter().flat_map(|pixel| pixel[0].to_le_bytes()).collect(),
        61 | 65 => short().into_iter().step_by(4).collect(),
        87..=93 => short().chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], pixel[3]]).collect(),
        95 | 96 => {
            let variant = CompressionVariant::BC6H(BC6HSettings::basic());
            let pixels: Vec<[half::f16; 4]> = long().into_iter().map(|pixel| pixel.map(|number| half::f16::from_f32(number as f32 / 65535.0))).collect();
            let (wide, high, pixels) = whole_blocks(picture, &pixels);
            let mut blocks = vec![0; variant.blocks_byte_size(wide, high)];
            compress_rgba16(variant, pixels.as_flattened(), &mut blocks, wide, high, 4 * wide);
            blocks
        }
        _ => {
            let variant = match dxgi {
                70..=72 => CompressionVariant::BC1,
                73..=75 => CompressionVariant::BC2,
                76..=78 => CompressionVariant::BC3,
                79 | 80 => CompressionVariant::BC4,
                82 | 83 => CompressionVariant::BC5,
                97..=99 => CompressionVariant::BC7(BC7Settings::alpha_basic()),
                _ => bail!("pictures cannot be written in the format {}", format_name(dxgi)),
            };
            let pixels: Vec<[u8; 4]> = values(&short()).collect();
            let (wide, high, pixels) = whole_blocks(picture, &pixels);
            let mut blocks = vec![0; variant.blocks_byte_size(wide, high)];
            compress_rgba8(variant, pixels.as_flattened(), &mut blocks, wide, high, 4 * wide);
            blocks
        }
    })
}

/// The width, height and pixels of a picture made large enough for whole blocks by repeating its last pixels.
fn whole_blocks<T: Copy>(picture: &Picture, pixels: &[T]) -> (u32, u32, Vec<T>) {
    let (wide, high) = (picture.width.next_multiple_of(4), picture.height.next_multiple_of(4));
    let row = |y: u32| &pixels[y.min(picture.height - 1) as usize * picture.width as usize..][..picture.width as usize];
    let all = (0..high).flat_map(|y| (0..wide).map(move |x| row(y)[x.min(picture.width - 1) as usize])).collect();
    (wide, high, all)
}

/// The format with the same bytes whose numbers are the colours themselves.
pub fn linear(dxgi: u32) -> u32 {
    match dxgi {
        91 => 87,
        93 => 88,
        29 | 72 | 75 | 78 | 99 => dxgi - 1,
        other => other,
    }
}

/// What programs call the format.
pub fn format_name(dxgi: u32) -> String {
    const NAMES: [(u32, &str); 32] = [
        (2, "R32G32B32A32_FLOAT"), (10, "R16G16B16A16_FLOAT"), (11, "R16G16B16A16_UNORM"), (24, "R10G10B10A2_UNORM"), (26, "R11G11B10_FLOAT"),
        (27, "R8G8B8A8_TYPELESS"), (28, "R8G8B8A8_UNORM"), (34, "R16G16_FLOAT"), (35, "R16G16_UNORM"), (41, "R32_FLOAT"), (49, "R8G8_UNORM"),
        (53, "R16_TYPELESS"), (54, "R16_FLOAT"), (56, "R16_UNORM"), (57, "R16_UINT"), (61, "R8_UNORM"), (65, "A8_UNORM"), (71, "BC1_UNORM"),
        (74, "BC2_UNORM"), (77, "BC3_UNORM"), (80, "BC4_UNORM"), (81, "BC4_SNORM"), (83, "BC5_UNORM"), (84, "BC5_SNORM"), (87, "B8G8R8A8_UNORM"),
        (88, "B8G8R8X8_UNORM"), (90, "B8G8R8A8_TYPELESS"), (92, "B8G8R8X8_TYPELESS"), (95, "BC6H_UF16"), (96, "BC6H_SF16"), (97, "BC7_TYPELESS"),
        (98, "BC7_UNORM"),
    ];
    let same = linear(dxgi);
    match NAMES.iter().find(|name| name.0 == same) {
        Some((_, name)) if same == dxgi => name.to_string(),
        Some((_, name)) => format!("{name}_SRGB"),
        None => format!("{dxgi} (DXGI)"),
    }
}

#[cfg(test)]
pub mod tests {
    use nyxara_core::platform::XBOX_SERIES;
    use nyxara_formats::textures::texture::*;

    /// An empty texture, as a dictionary has it.
    pub fn blank(dxgi: u8, width: u32, height: u32, levels: u32) -> Texture {
        let texture = Texture {
            name: "blank".into(), width, height, depth: 1, sort: Sort::Flat, levels, format: (XBOX_SERIES.picture)(dxgi), tiles: 5, platform: &XBOX_SERIES, data: Vec::new(), at: 0,
        };
        let total = texture.layout().unwrap().total as usize;
        Texture { data: vec![0; total], ..texture }
    }

    /// The same with bytes that differ everywhere.
    pub fn noisy(dxgi: u8, width: u32, height: u32, levels: u32) -> Texture {
        let mut state = 0x2545_F491u32;
        let mut texture = blank(dxgi, width, height, levels);
        texture.data.iter_mut().for_each(|byte| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *byte = state as u8;
        });
        texture
    }

    fn flat(width: u32, height: u32, pixel: [u8; 4]) -> Picture {
        Picture { width, height, pixel: Pixel::Rgba8, bytes: pixel.repeat((width * height) as usize) }
    }

    #[test]
    fn tiles_and_rows() {
        // a pattern of 4 x 2 elements, two tiles beside each other and two below
        let tile = Tile::new("xyx");
        assert_eq!((tile.wide, tile.high()), (4, 2));
        assert_eq!(tile.places, [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (3, 0), (2, 1), (3, 1)]);
        let place = Place { at: 0, bytes: 32, tiles: [8, 4], start: [1, 1], size: [5, 3] };
        let mut rows = vec![99; 15];
        tile.elements(&place, |stored, row| rows[row] = stored);
        assert_eq!(rows, [3, 6, 7, 10, 11, 17, 20, 21, 24, 25, 19, 22, 23, 26, 27]);
        // every level comes back from its tiles, and no two share an element
        for (dxgi, width, height, levels) in [(28, 100, 60, 7), (61, 64, 64, 7), (49, 33, 200, 5), (71, 128, 64, 8), (99, 260, 130, 9), (11, 40, 40, 1)] {
            let texture = noisy(dxgi, width, height, levels);
            let layout = texture.layout().unwrap();
            let mut copy = vec![0; texture.data.len()];
            for (place, rows) in layout.levels.iter().zip(texture.all_levels().unwrap()) {
                layout.write(&mut copy, place, &rows);
            }
            let copy = Texture { data: copy, ..texture.clone() };
            assert!(copy.all_levels().unwrap() == texture.all_levels().unwrap(), "{dxgi}");
        }
    }

    #[test]
    fn pictures_go_in_and_come_back() {
        for dxgi in [28, 87, 71, 77, 99] {
            let texture = noisy(dxgi, 64, 32, 6);
            let mut file = [vec![7; 16], texture.data.clone()].concat();
            let texture = Texture { at: 16, ..texture };
            // its own picture changes nothing, with 16 bits neither
            let own = texture.picture().unwrap();
            let long = Picture { pixel: Pixel::Rgba16, bytes: own.bytes.iter().flat_map(|byte| [byte ^ 0x55, *byte]).collect(), ..own };
            assert!(!texture.replace(&mut file, &own).unwrap() && !texture.replace(&mut file, &long).unwrap() && file[16..] == texture.data);
            assert!(texture.replace(&mut file, &flat(64, 32, [255, 0, 255, 255])).unwrap());
            let new = Texture { data: file[16..].to_vec(), ..texture.clone() };
            for (level, rows) in new.all_levels().unwrap().into_iter().enumerate() {
                let picture = decode(dxgi.into(), 64 >> level, (32 >> level).max(1), rows).unwrap();
                assert!(picture.bytes.chunks_exact(4).all(|pixel| pixel == [255, 0, 255, 255]), "{dxgi}, level {level}");
            }
            assert!(texture.replace(&mut file, &flat(32, 32, [0; 4])).unwrap_err().to_string().contains("64 x 32"));
        }
    }

    #[test]
    fn only_changed_blocks_are_made_anew() {
        let texture = noisy(99, 64, 64, 4);
        let mut picture = texture.picture().unwrap();
        // pixels 20 to 23 in both directions: one block, then a quarter of one, and so on
        for y in 20..24 {
            picture.bytes[4 * (64 * y + 20)..4 * (64 * y + 24)].fill(200);
        }
        let mut data = texture.data.clone();
        assert!(texture.replace(&mut data, &picture).unwrap());
        let new = Texture { data, ..texture.clone() };
        for (level, (old, new)) in texture.all_levels().unwrap().iter().zip(new.all_levels().unwrap()).enumerate() {
            let wide = 16 >> level;
            let changed: Vec<usize> = old.chunks_exact(16).zip(new.chunks_exact(16)).enumerate().filter(|(_, (old, new))| old != new).map(|(block, _)| block).collect();
            assert_eq!(changed, [(20 >> level) / 4 * wide + (20 >> level) / 4], "level {level}");
        }
    }

    #[test]
    fn pixel_formats_keep_their_bits() {
        for dxgi in [11, 24, 28, 34, 49, 56, 61, 65, 87] {
            let texture = noisy(dxgi, 16, 16, 1);
            let picture = Picture::read(&texture.png().unwrap()).unwrap();
            assert!(encode(dxgi.into(), &picture).unwrap() == texture.first_level().unwrap(), "{dxgi}");
        }
        assert!(blank(10, 8, 8, 1).png().is_err());
        assert_eq!([format_name(99), format_name(28), format_name(200)], ["BC7_UNORM_SRGB", "R8G8B8A8_UNORM", "200 (DXGI)"]);
        // no alpha in this one, whatever is there
        assert_eq!(decode(88, 1, 1, vec![1, 2, 3, 4]).unwrap().bytes, [3, 2, 1, 255]);
        // bright colours: what a PNG file can have of them
        let texture = blank(95, 8, 8, 1);
        let mut data = texture.data.clone();
        assert!(texture.replace(&mut data, &flat(8, 8, [128, 64, 255, 255])).unwrap() && data != texture.data);
    }

    #[test]
    fn light_is_not_cut_off() {
        let halves = |numbers: [f32; 4]| numbers.iter().flat_map(|&one| nyxara_core::resource::to_half(one).to_le_bytes()).collect::<Vec<u8>>();
        assert_eq!(light(10, 1, 1, halves([4.0, 0.5, 0.0, 1.0])).unwrap(), [[4.0, 0.5, 0.0, 1.0]]);
        assert_eq!(light(34, 1, 1, halves([2.0, 8.0, 0.0, 0.0])[..4].to_vec()).unwrap(), [[2.0, 8.0, 0.0, 1.0]]);
        // 1.0 is 15 for the power and no digits: in 11, 11 and 10 bits; 2.0 is one power more
        assert_eq!(light(26, 1, 1, (15u32 << 6 | 16 << 17 | 15 << 27).to_le_bytes().to_vec()).unwrap(), [[1.0, 2.0, 1.0, 1.0]]);
        assert_eq!(light(28, 1, 1, vec![255, 0, 51, 255]).unwrap(), [[1.0, 0.0, 0.2, 1.0]]);
        // the brightest becomes white, the others stay in their order, and what fits a screen is as it was
        let picture = shown(10, 2, 1, [halves([16.0, 4.0, 1.0, 1.0]), halves([0.0, f32::NAN, 0.25, 1.0])].concat()).unwrap();
        assert!(picture.bytes[0] == 255 && picture.bytes[0] > picture.bytes[1] && picture.bytes[1] > picture.bytes[2] && picture.bytes[4..6] == [0, 0]);
        assert_eq!(shown(10, 1, 1, halves([1.0, 0.0, 0.0, 0.5])).unwrap().bytes, [255, 0, 0, 128]);
        assert_eq!(shown(28, 1, 1, vec![1, 2, 3, 4]).unwrap().bytes, [1, 2, 3, 4]);
    }

    /// A block of one bright colour is as bright afterwards.
    #[test]
    fn blocks_of_light() {
        let pixels: Vec<half::f16> = [6.0, 3.0, 1.5, 1.0].map(half::f16::from_f32).repeat(16);
        let mut blocks = vec![0; 16];
        compress_rgba16(CompressionVariant::BC6H(BC6HSettings::slow()), &pixels, &mut blocks, 4, 4, 4);
        for (width, height) in [(4, 4), (3, 2)] {
            let got = light(95, width, height, blocks.clone()).unwrap();
            assert!(got.len() == (width * height) as usize && got.iter().all(|pixel| pixel.iter().zip([6.0, 3.0, 1.5, 1.0]).all(|(got, right)| (got - right).abs() < 0.1)), "{got:?}");
        }
        assert!(light(95, 8, 4, blocks).is_err());
    }

    #[test]
    fn several_pictures_and_volumes() {
        let one = noisy(28, 32, 32, 3);
        let two = Texture { depth: 2, data: [&one.data[..], &one.data.iter().rev().copied().collect::<Vec<u8>>()].concat(), ..one.clone() };
        let pictures = two.pictures().unwrap();
        assert!(pictures.len() == 2 && pictures[0] == one.all_levels().unwrap() && pictures[1] != pictures[0]);
        assert!(two.all_levels().unwrap_err().is::<NotRead>());

        // each pixel of a volume says where it is
        let mut volume = Texture { sort: Sort::Volume, depth: 9, data: vec![0; 2 * 4 * 512 * 8], ..blank(10, 16, 16, 1) };
        for number in 0..volume.data.len() / 8 {
            let (tile, inside) = (number / 512, number % 512);
            let bits = |from: usize| inside >> from & 1 | (inside >> (from + 3) & 1) << 1 | (inside >> (from + 6) & 1) << 2;
            let place = [bits(0) + tile % 2 * 8, bits(2) + tile / 2 % 2 * 8, bits(1) + tile / 4 * 8].map(|at| at as u8);
            volume.data[8 * number..8 * number + 3].copy_from_slice(&place);
        }
        let layers = volume.pictures().unwrap();
        assert_eq!(layers.len(), 9);
        for (z, layer) in layers.iter().enumerate() {
            for (number, pixel) in layer[0].chunks_exact(8).enumerate() {
                assert_eq!(pixel[..3], [number as u8 % 16, number as u8 / 16, z as u8]);
            }
        }
        assert!(Texture { levels: 2, ..volume }.pictures().unwrap_err().is::<NotRead>());
    }

    #[test]
    fn a_dictionary() {
        use nyxara_core::resource::making::Put;
        const FIRST: usize = 0x200;
        let picture = noisy(28, 32, 32, 1);
        // one in a format that is not known: its size is given all the same
        let mut file = vec![0; FIRST + 0x800 + picture.data.len()];
        file[FIRST + 0x800..].copy_from_slice(&picture.data);
        file.put_address(0x20, 0x60);
        file.put_address(0x30, 0x70);
        [0x28, 0x38].into_iter().for_each(|at| file.put(at, [2]));
        file.put(0x64, 0xABCDu32.to_le_bytes());
        for (number, (format, bytes, at)) in [(13u8, 8u16, 0u64), (28, 4, 0x800)].into_iter().enumerate() {
            let head = 0x80 + 0x60 * number;
            file.put_address(0x70 + 8 * number, head);
            file.put(head + 8, if number == 0 { 256u32 } else { 1024 }.to_le_bytes());
            file.put(head + 0xC, (0x3000 | bytes).to_le_bytes());
            file.put(head + 0x18, (0x6000_0000 + at).to_le_bytes());
            file.put(head + 0x38, [32, 0, 32, 0, 1, 0, 1, format, 5, 0, 1]);
        }
        file.put_address(0x80 + 0x30, 0x1C0);
        file.put(0x1C8, b"first");
        let textures = dictionary(&XBOX_SERIES, &file, FIRST).unwrap();
        assert_eq!(textures.iter().map(|texture| (&texture.name[..], texture.data.len(), texture.at)).collect::<Vec<_>>(), [("first", 2048, FIRST), ("0x0000abcd", 4096, FIRST + 0x800)]);
        assert!(textures[1].picture().unwrap() == picture.picture().unwrap() && textures[0].picture().is_err());
        file.put(0x38, [3]);
        assert!(dictionary(&XBOX_SERIES, &file, FIRST).is_err());
        assert!(dictionary(&XBOX_SERIES, &[0; 0x40], 0x40).unwrap().is_empty() && dictionary(&XBOX_SERIES, &[0; 0x20], 0x20).is_err());
    }

    /// The number of elements and the bytes of one are what the format says, for every texture of the game.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn sizes_of_all_dictionaries() {
        let (mut count, mut unknown) = (0, 0);
        nyxara_core::testing::virtual_blocks(&[5], |path, _, contents, first| {
            for texture in dictionary(&XBOX_SERIES, contents, first).unwrap_or_else(|error| panic!("{path}: {error:#}")) {
                count += 1;
                match texture.layout() {
                    Ok(layout) if texture.sort != Sort::Volume => assert_eq!(layout.total * texture.depth as u64, texture.data.len() as u64, "{path}/{}", texture.name),
                    _ => unknown += 1,
                }
            }
        });
        println!("{count} textures, {unknown} of them volumes or in formats that are not known");
        assert!(count > 0);
    }
}
