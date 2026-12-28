//! What depends on the platform a copy of the game is made for: the program's name, the letter its file
//! endings start with, and how pictures lie in memory. Only the Xbox Series version is known.
//!
//! A picture is stored in square tiles. Inside one, the bits of an element's place number are bits of its
//! x and y, in an order that depends on the element's size (`pattern`). An element is a pixel, or a block
//! of 4 x 4 pixels in the compressed formats.

use nyxara_core::error::{Context, Result};

pub struct Platform {
    /// What the endings of resources start with; an archive has it in its header.
    pub letter: u8,
    pub name: &'static str,
    /// The file name of the game's program.
    pub program: &'static str,
    /// The picture format with this number in a dictionary.
    pub picture: fn(u8) -> Format,
    /// How a dictionary's pictures of this tile mode are stored, if that is known.
    pub tiles: fn(u8) -> Option<&'static Tiling>,
    /// The same platform for the pictures in its texture stores, which number the tile modes otherwise.
    pub in_stores: &'static Platform,
    /// The first bytes of a texture store.
    pub store_start: &'static [u8; 4],
    /// The number of levels of a picture in a store, from the first two words that describe it.
    pub store_levels: fn(u32, u32) -> u32,
}

/// What the pixels of a picture are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    /// The bytes of an element. None: Nyxara cannot read the format.
    pub element: Option<usize>,
    /// Whether an element is a block of 4 x 4 pixels.
    pub blocks: bool,
    /// The number that DDS files know the format by.
    pub dds: u32,
}

/// A way to store pictures in tiles.
pub struct Tiling {
    /// Where the levels of a picture lie, and the bytes they take together: from the order of the bits, the
    /// bytes of an element, its width in pixels, and the picture's width, height and levels.
    pub levels: fn(&str, u64, u32, u32, u32, u32) -> Option<(Vec<Place>, u64)>,
    /// The order of the place bits in a tile, from the lowest: each is the next bit of x or of y. It depends
    /// on the bytes of an element, and on whether that is a block.
    pub order: fn(usize, bool) -> Option<&'static str>,
}

/// Where a level lies. The pairs are across and down, in elements.
pub struct Place {
    /// The bytes of the whole tiles that hold it: where they start, and how many there are.
    pub at: u64,
    pub bytes: u64,
    pub tiles: [u32; 2],
    /// Where the level starts in these tiles.
    pub start: [u32; 2],
    pub size: [u32; 2],
}

pub static PLATFORMS: [&Platform; 1] = [&XBOX_SERIES];

pub static XBOX_SERIES: Platform = Platform {
    name: "Xbox Series",
    program: "game_scarlett_master.exe",
    letter: b'z',
    tiles: |mode| (mode == 5).then_some(&SMALL_TILES),
    picture: format,
    store_start: b"RDS5",
    // the levels that are streamed and those that always stay
    store_levels: |first, second| (first >> 28) + (second & 7),
    in_stores: &XBOX_STORES,
};

static XBOX_STORES: Platform = Platform {
    name: "Xbox Series texture store",
    tiles: |mode| match mode {
        0 => Some(&GFX10_64K),
        1..=3 => Some(&SMALL_TILES),
        _ => None,
    },
    in_stores: &XBOX_STORES,
    ..XBOX_SERIES
};

/// Tiles of 4 KiB.
static SMALL_TILES: Tiling = Tiling { order: |bytes, block| pattern(&["xxxxyyyyyxyx", "xxxyyyxyxyx", "xxyyyxyxyx", "xyyxxyxyx", "yyxxyxyx"], bytes, block), levels: levels };
/// Tiles of 64 KiB, in texture stores only.
pub static GFX10_64K: Tiling = Tiling { order: |bytes, block| pattern(&["xxxyyyxyyxyxyxyx", "xxxyyyxyxyxyxyx", "xxyyxyyxyxyxyx", "xyxxyyxyxyxyx", "xyxyyxyxyxyx"], bytes, block), levels: levels };

/// The pattern for elements of 1, 2, 4, 8 or 16 bytes. Blocks have at least 8, pixels at most 8.
fn pattern(by_size: &[&'static str; 5], bytes: usize, block: bool) -> Option<&'static str> {
    let known = if block { [8, 16].contains(&bytes) } else { [1, 2, 4, 8].contains(&bytes) };
    known.then(|| by_size[bytes.ilog2() as usize])
}

fn format(code: u8) -> Format {
    let (bytes, block) = match code {
        // BC1 and BC4, then the other compressed ones
        70..=72 | 79..=81 => (Some(8), true),
        73..=78 | 82..=84 | 94..=99 => (Some(16), true),
        // four channels of 16 bits; of 8 bits, 10 bits, two of 16, one of 32; two of 8, one of 16; one of 8
        10 | 11 => (Some(8), false),
        24 | 27..=32 | 34 | 41 | 87..=93 => (Some(4), false),
        49 | 53..=57 => (Some(2), false),
        61 | 65 => (Some(1), false),
        _ => (None, false),
    };
    Format { element: bytes, blocks: block, dds: code.into() }
}

/// The width and height of what these place bits cover.
fn span(pattern: &str) -> (u32, u32) {
    let wide = pattern.matches('x').count();
    (1 << wide, 1 << (pattern.len() - wide))
}

/// The smallest levels share one tile, which comes first; the other levels follow it from small to large,
/// each in tiles of its own.
fn levels(pattern: &str, bytes: u64, pixels: u32, width: u32, height: u32, count: u32) -> Option<(Vec<Place>, u64)> {
    if width == 0 || height == 0 || !(1..=32).contains(&count) {
        return None;
    }
    let size = |level: u32| [width, height].map(|side| (side >> level).max(1).div_ceil(pixels));
    let (tile_w, tile_h) = span(pattern);
    let tile = bytes << pattern.len();
    let room = if tile == 0x1_0000 { 12 } else { 8 };
    let shared = match count {
        1 => 1,
        _ => (0..count).find(|&level| {
            let [w, h] = size(level);
            w <= tile_w / 2 && h <= tile_h && count - level <= room
        }).unwrap_or(count),
    };
    let mut end = if shared < count { tile } else { 0 };
    let mut places = Vec::with_capacity(count as usize);
    for level in (0..count).rev() {
        let size = size(level);
        places.push(if level < shared {
            let [across, down] = [size[0].div_ceil(tile_w), size[1].div_ceil(tile_h)];
            let bytes = u64::from(across).checked_mul(down.into())?.checked_mul(tile)?;
            let at = end;
            end = end.checked_add(bytes)?;
            Place { at, bytes, tiles: [across * tile_w, down * tile_h], start: [0, 0], size }
        } else {
            let (x, y) = shared_place(pattern, bytes, room - 1 - (level - shared));
            if x + size[0] > tile_w || y + size[1] > tile_h {
                return None;
            }
            Place { at: 0, bytes: tile, tiles: [tile_w, tile_h], start: [x, y], size }
        });
    }
    places.reverse();
    Some((places, end))
}

/// Where the level in this slot starts in the shared tile. The tile is cut into pieces of 256 bytes, whose
/// numbers have the bits of y and x in turn. The first slots are one piece apart, the later ones double.
fn shared_place(pattern: &str, bytes: u64, slot: u32) -> (u32, u32) {
    let piece = if slot < 7 { slot } else { 1 << (slot - 4) };
    let every_other = |bits: u32| (0..16).fold(0, |all, n| all | (bits >> (2 * n) & 1) << n);
    let (w, h) = span(&pattern[..8 - bytes.ilog2() as usize]);
    (every_other(piece >> 1) * w, every_other(piece) * h)
}

/// The platform whose endings start with `letter`.
pub fn by_letter(letter: u8) -> Result<&'static Platform> {
    PLATFORMS.into_iter().find(|platform| platform.letter == letter).with_context(|| {
        let known = PLATFORMS.map(|platform| format!("'{}' for {}", platform.letter as char, platform.name)).join(", ");
        format!("made for a platform Nyxara does not know: '{}' (known: {known})", letter.escape_ascii())
    })
}

impl Platform {
    /// A resource's ending here, with its dot: "td" is ".ztd" on Xbox Series.
    pub fn ext(&self, rest: &str) -> String {
        [".", (self.letter as char).encode_utf8(&mut [0; 4]), rest].concat()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::platform::*;

    #[test]
    fn platforms_by_letter() {
        assert_eq!((by_letter(b'z').unwrap().name, XBOX_SERIES.ext("td")), ("Xbox Series", ".ztd".to_string()));
        assert!(by_letter(b'q').err().unwrap().to_string().contains("'q'"));
    }

    /// Every pattern fills its tile, and no level of a picture lies on another.
    #[test]
    fn levels_do_not_overlap() {
        for (tiling, tile) in [(&SMALL_TILES, 4096u64), (&GFX10_64K, 0x1_0000)] {
            for (bytes, block) in [(1, false), (2, false), (4, false), (8, false), (8, true), (16, true)] {
                let pattern = (tiling.order)(bytes, block).unwrap();
                assert_eq!((bytes as u64) << pattern.len(), tile);
                for (w, h) in [(1024, 1024), (512, 64), (40, 200), (4, 4), (1, 1)] {
                    let count = 32 - u32::max(w, h).leading_zeros();
                    let Some((places, total)) = (tiling.levels)(pattern, bytes as u64, if block { 4 } else { 1 }, w, h, count) else { continue };
                    assert_eq!((places.len() as u32, total % tile), (count, 0));
                    for (n, a) in places.iter().enumerate() {
                        assert!((0..2).all(|side| a.start[side] + a.size[side] <= a.tiles[side]) && a.at + a.bytes <= total);
                        let before = |a: &Place, b: &Place| a.at + a.bytes <= b.at || (0..2).any(|side| a.start[side] + a.size[side] <= b.start[side]);
                        let apart = |b: &Place| before(a, b) || before(b, a);
                        assert!(places[n + 1..].iter().all(apart), "{pattern} {w} x {h}, level {n}");
                    }
                }
            }
            assert!((tiling.order)(16, false).is_none() && (tiling.order)(3, false).is_none() && (tiling.order)(4, true).is_none());
        }
    }
}
