//! The letters of the game's menus. Its movies (`.gfx`, a form of Flash) have fonts as outlines; each becomes a TrueType file.
//!
//! A movie is a head and tags: a number of 16 bits with the sort (the upper 10) and the length. Tag 75 is a font: outlines in a square
//! of 20480 units with y down, made of straight pieces and curves with one point between, all packed bit by bit; then the letter of
//! each, and how far each goes. TrueType has the same curves, y up, and here 2048 units for the square.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::Cursor;
use std::borrow::Cow;
use std::io::Read;

const FONT: u16 = 75;
/// How many units of the movie are one of the file.
const SMALLER: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Corner {
    x: i32,
    y: i32,
    /// Whether the outline goes through it, or is only pulled to it.
    on: bool,
}

#[derive(Default)]
struct Letter {
    code: u16,
    wide: i32,
    outlines: Vec<Vec<Corner>>,
}

pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    letters: Vec<Letter>,
    /// How far the letters go up and down, and what is between two lines.
    up: i32,
    down: i32,
    between: i32,
}

pub fn is_movie(contents: &[u8]) -> bool {
    [b"GFX", b"CFX", b"FWS", b"CWS"].iter().any(|magic| contents.starts_with(&magic[..])) && contents.get(3).is_some_and(|version| (3..=50).contains(version))
}

/// Bits, the highest of a byte first.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, count: u32) -> Result<u32> {
        ensure!(count <= 32 && self.at + count as usize <= 8 * self.bytes.len(), "an outline ends in the middle");
        Ok((0..count).fold(0, |number, _| {
            let bit = self.bytes[self.at / 8] >> (7 - self.at % 8) & 1;
            self.at += 1;
            number << 1 | bit as u32
        }))
    }

    fn signed(&mut self, count: u32) -> Result<i32> {
        if count == 0 { return Ok(0); }
        Ok((self.take(count)? << (32 - count)) as i32 >> (32 - count))
    }

    fn set(&mut self) -> Result<bool> {
        Ok(self.take(1)? == 1)
    }
}

/// How many bytes a rectangle has: 5 bits say how many each of its four numbers has.
fn rectangle(first: u8) -> usize {
    (5 + 4 * (first as usize >> 3)).div_ceil(8)
}

/// The outlines of one letter, in the movie's units.
fn outlines(bytes: &[u8]) -> Result<Vec<Vec<Corner>>> {
    let mut bits = Bits { bytes, at: 0 };
    let (fill, line) = (bits.take(4)?, bits.take(4)?);
    let (mut all, mut x, mut y) = (Vec::<Vec<Corner>>::new(), 0i32, 0i32);
    let add = |all: &mut Vec<Vec<Corner>>, corner: Corner| if let Some(last) = all.last_mut() { last.push(corner) };
    loop {
        if !bits.set()? {
            let [styles, own_line, second, first, moves] = [bits.set()?, bits.set()?, bits.set()?, bits.set()?, bits.set()?];
            if ![styles, own_line, second, first, moves].contains(&true) { break; }
            ensure!(!styles, "a letter has colours of its own");
            if moves {
                let count = bits.take(5)?;
                (x, y) = (bits.signed(count)?, bits.signed(count)?);
                all.push(vec![Corner { x, y, on: true }]);
            }
            if first { bits.take(fill)?; }
            if second { bits.take(fill)?; }
            if own_line { bits.take(line)?; }
            continue;
        }
        if all.is_empty() { all.push(vec![Corner { x, y, on: true }]); }
        let straight = bits.set()?;
        let count = bits.take(4)? + 2;
        if straight {
            let (both, up) = { let both = bits.set()?; (both, !both && bits.set()?) };
            if both || !up { x = x.wrapping_add(bits.signed(count)?); }
            if both || up { y = y.wrapping_add(bits.signed(count)?); }
        } else {
            (x, y) = (x.wrapping_add(bits.signed(count)?), y.wrapping_add(bits.signed(count)?));
            add(&mut all, Corner { x, y, on: false });
            (x, y) = (x.wrapping_add(bits.signed(count)?), y.wrapping_add(bits.signed(count)?));
        }
        add(&mut all, Corner { x, y, on: true });
    }
    Ok(all)
}

/// An outline in the units of the file. It ends where it began without saying so, and has no point twice.
fn smaller(outline: Vec<Corner>) -> Option<Vec<Corner>> {
    let unit = |number: i32| (number as f32 / SMALLER).round().clamp(-16000.0, 16000.0) as i32;
    let mut small: Vec<Corner> = outline.into_iter().map(|corner| Corner { x: unit(corner.x), y: -unit(corner.y), on: corner.on }).collect();
    small.dedup();
    while small.len() > 1 && small.last() == small.first() { small.pop(); }
    (small.len() > 2).then_some(small)
}

/// All fonts with letters in a movie.
pub fn read(contents: &[u8]) -> Result<Vec<Font>> {
    ensure!(is_movie(contents), "this is no movie of the menus");
    let mut inside = Cow::Borrowed(&contents[8.min(contents.len())..]);
    if contents[0] == b'C' {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(&inside[..]).take(1 << 30).read_to_end(&mut out).context("unpacking the movie")?;
        inside = Cow::Owned(out);
    }
    let mut file = Cursor { bytes: &inside, at: 0 };
    let first = *inside.first().context("the movie is empty")?;
    file.take(rectangle(first) + 4)?;
    let mut fonts = Vec::new();
    while let Ok(head) = file.get::<u16>() {
        let (sort, mut length) = (head >> 6, (head & 63) as usize);
        if length == 63 { length = file.get::<u32>()? as usize; }
        let tag = file.take(length)?;
        if sort == 0 { break; }
        if sort == FONT { fonts.extend(Some(font(tag)?).filter(|font| !font.letters.is_empty())); }
    }
    Ok(fonts)
}

fn font(tag: &[u8]) -> Result<Font> {
    let mut file = Cursor { bytes: tag, at: 2 };
    let flags = file.get::<u8>()?;
    let _language = file.get::<u8>()?;
    let length = file.get::<u8>()?;
    let name = String::from_utf8_lossy(file.take(length.into())?).trim_end_matches('\0').to_string();
    let count = file.get::<u16>()? as usize;
    let (measured, long, wide) = (flags & 0x80 != 0, flags & 8 != 0, flags & 4 != 0);
    let table = file.at;
    let mut font = Font { name, bold: flags & 1 != 0, italic: flags & 2 != 0, letters: Vec::new(), up: 1600, down: 448, between: 0 };
    if count == 0 { return Ok(font); }
    let place = |number: usize| -> Result<usize> {
        let mut at = Cursor { bytes: tag, at: table + number * if long { 4 } else { 2 } };
        Ok(table + if long { at.get::<u32>()? as usize } else { at.get::<u16>()? as usize })
    };
    // the last place is where the codes begin
    let places = (0..=count).map(place).collect::<Result<Vec<_>>>()?;
    file.at = places[count];
    let codes: Vec<u16> = if wide { file.list(count)? } else { file.take(count)?.iter().map(|code| u16::from(*code)).collect() };
    let unit = |number: i32| (number as f32 / SMALLER).round() as i32;
    let mut ways = vec![1024; count];
    if measured {
        (font.up, font.down) = (unit(file.get::<u16>()? as i32), unit(file.get::<u16>()? as i32));
        font.between = unit(file.get::<i16>()? as i32);
        ways = file.list::<i16>(count)?.into_iter().map(|way| unit(way.into())).collect();
    }
    for number in 0..count {
        let bytes = tag.get(places[number]..places[number + 1]).context("a letter outside of its font")?;
        let outlines = outlines(bytes).with_context(|| format!("letter {number} of the font {}", font.name))?.into_iter().filter_map(smaller).collect();
        font.letters.push(Letter { code: codes[number], wide: ways[number].clamp(0, 0xFFFF), outlines });
    }
    font.letters.sort_by_key(|letter| letter.code);
    font.letters.dedup_by_key(|letter| letter.code);
    Ok(font)
}

/// Numbers with their highest byte first, as this sort of file has them.
#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn short(&mut self, all: &[i32]) -> &mut Out {
        self.0.extend(all.iter().flat_map(|number| (*number as u16).to_be_bytes()));
        self
    }

    fn long(&mut self, all: &[u32]) -> &mut Out {
        self.0.extend(all.iter().flat_map(|number| number.to_be_bytes()));
        self
    }
}

/// The least and the greatest x and y of some outlines.
fn limits<'a>(outlines: impl Iterator<Item = &'a Vec<Corner>>) -> Option<[i32; 4]> {
    outlines.flatten().fold(None, |all: Option<[i32; 4]>, corner| {
        let [a, b, c, d] = all.unwrap_or([corner.x, corner.y, corner.x, corner.y]);
        Some([a.min(corner.x), b.min(corner.y), c.max(corner.x), d.max(corner.y)])
    })
}

fn drawn(letter: &Letter) -> Vec<u8> {
    let mut out = Out::default();
    let Some([left, low, right, high]) = limits(letter.outlines.iter()) else { return out.0 };
    out.short(&[letter.outlines.len() as i32, left, low, right, high]);
    let mut last = -1;
    for outline in &letter.outlines {
        last += outline.len() as i32;
        out.short(&[last]);
    }
    out.short(&[0]);
    out.0.extend(letter.outlines.iter().flatten().map(|corner| corner.on as u8));
    let (mut ways, mut before) = ([Vec::new(), Vec::new()], (0, 0));
    for corner in letter.outlines.iter().flatten() {
        ways[0].push(corner.x - before.0);
        ways[1].push(corner.y - before.1);
        before = (corner.x, corner.y);
    }
    ways.iter().for_each(|way| { out.short(way); });
    out.0.resize(out.0.len().next_multiple_of(4), 0);
    out.0
}

/// Which letter has which code: rows of codes that follow each other.
fn codes(letters: &[Letter]) -> Vec<u8> {
    let mut rows: Vec<[i32; 3]> = Vec::new();
    for (number, letter) in letters.iter().enumerate().filter(|letter| letter.1.code < 0xFFFF) {
        let (code, own) = (letter.code as i32, number as i32 + 1);
        match rows.last_mut() {
            Some(row) if row[1] + 1 == code && row[2] + code - row[0] == own => row[1] = code,
            _ => rows.push([code, code, own]),
        }
    }
    rows.push([0xFFFF, 0xFFFF, 0]);
    let count = rows.len() as i32;
    let power = (count as u32).ilog2();
    let near = 2 << power;
    let mut out = Out::default();
    // one table: for Windows, with these letters, 12 bytes from here
    out.short(&[0, 1, 3, 1]).long(&[12]).short(&[4, 16 + 8 * count, 0, 2 * count, near, power as i32, 2 * count - near]);
    rows.iter().for_each(|row| { out.short(&[row[1]]); });
    out.short(&[0]);
    rows.iter().for_each(|row| { out.short(&[row[0]]); });
    rows.iter().for_each(|row| { out.short(&[if row[2] == 0 { 1 } else { row[2] - row[0] }]); });
    rows.iter().for_each(|_| { out.short(&[0]); });
    out.0
}

impl Font {
    /// What its file is called: its name and how it is written.
    pub fn title(&self) -> String {
        let name = if self.name.trim().is_empty() { "Font" } else { self.name.trim() };
        format!("{name}{}{}", if self.bold { " Bold" } else { "" }, if self.italic { " Italic" } else { "" })
    }

    /// How many letters it has.
    pub fn count(&self) -> usize {
        self.letters.len()
    }

    /// The font as a TrueType file.
    pub fn ttf(&self) -> Result<Vec<u8>> {
        if self.letters.len() >= 0xFFFF { bail!("the font has too many letters"); }
        let count = self.letters.len() as i32 + 1;
        let [left, low, right, high] = limits(self.letters.iter().flat_map(|letter| &letter.outlines)).unwrap_or_default();
        let widest = self.letters.iter().map(|letter| letter.wide).max().unwrap_or(0);
        let style = self.bold as i32 | (self.italic as i32) << 1;

        // the first letter stands for all that the font does not have: an empty one
        let (mut shapes, mut places) = (Vec::new(), vec![0u32, 0]);
        for letter in &self.letters {
            shapes.extend(drawn(letter));
            places.push(shapes.len() as u32);
        }
        let mut wide = Out::default();
        wide.short(&[1024, 0]);
        for letter in &self.letters { wide.short(&[letter.wide, limits(letter.outlines.iter()).map_or(0, |limits| limits[0])]); }

        let mut head = Out::default();
        head.long(&[0x0001_0000, 0x0001_0000, 0, 0x5F0F_3CF5]).short(&[3, 2048]).long(&[0, 0, 0, 0]).short(&[left, low, right, high, style, 8, 2, 1, 0]);
        let mut lines = Out::default();
        lines.long(&[0x0001_0000]).short(&[self.up, -self.down, self.between, widest, left, 0, right, 1, 0, 0, 0, 0, 0, 0, 0, count]);
        let points = self.letters.iter().map(|letter| letter.outlines.iter().map(Vec::len).sum::<usize>()).max().unwrap_or(0);
        let parts = self.letters.iter().map(|letter| letter.outlines.len()).max().unwrap_or(0);
        let mut most = Out::default();
        most.long(&[0x0001_0000]).short(&[count, points as i32, parts as i32, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
        let known: Vec<i32> = self.letters.iter().map(|letter| letter.code as i32).collect();
        let mut system = Out::default();
        system.short(&[3, 1024, if self.bold { 700 } else { 400 }, 5, 0, 1434, 1331, 0, 287, 1434, 1331, 0, 983, 102, 530, 0]);
        system.0.extend([0; 10]);
        system.long(&[1, 0, 0, 0]).0.extend(b"NONE");
        system.short(&[match style { 0 => 0x40, style => (style & 1) << 5 | style >> 1 }, known.first().copied().unwrap_or(0), known.last().copied().unwrap_or(0), self.up, -self.down, self.between, self.up, self.down]).long(&[1, 0]).short(&[1024, 1434, 0, 32, 2]);

        let family = if self.name.trim().is_empty() { "Font".to_string() } else { self.name.trim().to_string() };
        let texts = [(1, family.clone()), (2, ["Regular", "Bold", "Italic", "Bold Italic"][style as usize].to_string()), (3, self.title()), (4, self.title()), (6, self.title().replace(|letter: char| !letter.is_ascii_alphanumeric(), "-"))];
        let (mut names, mut said) = (Out::default(), Out::default());
        names.short(&[0, texts.len() as i32, 6 + 12 * texts.len() as i32]);
        for (what, text) in &texts {
            let letters: Vec<i32> = text.encode_utf16().map(i32::from).collect();
            names.short(&[3, 1, 0x409, *what, 2 * letters.len() as i32, said.0.len() as i32]);
            said.short(&letters);
        }
        names.0.extend(said.0);
        let mut post = Out::default();
        post.long(&[0x0003_0000, if self.italic { 0xFFF4_0000 } else { 0 }]).short(&[-200, 100]).long(&[0, 0, 0, 0, 0]);
        let mut places_table = Out::default();
        places_table.long(&places);

        let tables: [(&[u8; 4], Vec<u8>); 10] = [(b"OS/2", system.0), (b"cmap", codes(&self.letters)), (b"glyf", shapes), (b"head", head.0), (b"hhea", lines.0), (b"hmtx", wide.0), (b"loca", places_table.0), (b"maxp", most.0), (b"name", names.0), (b"post", post.0)];
        Ok(joined(tables))
    }
}

fn sum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |all, four| all.wrapping_add((0..4).fold(0, |number, at| number << 8 | four.get(at).copied().unwrap_or(0) as u32)))
}

/// The tables behind a list of them. The head of the letters has a number that makes the sum of the whole file come out right.
fn joined(tables: [(&[u8; 4], Vec<u8>); 10]) -> Vec<u8> {
    let mut file = Out::default();
    file.long(&[0x0001_0000]).short(&[10, 128, 3, 32]);
    let mut at = 12 + 16 * tables.len();
    let mut head = 0;
    for (name, table) in &tables {
        if *name == b"head" { head = at; }
        file.0.extend(*name);
        file.long(&[sum(table), at as u32, table.len() as u32]);
        at += table.len().next_multiple_of(4);
    }
    for (_, table) in tables {
        file.0.extend(table);
        file.0.resize(file.0.len().next_multiple_of(4), 0);
    }
    let right = 0xB1B0_AFBAu32.wrapping_sub(sum(&file.0));
    file.0[head + 8..head + 12].copy_from_slice(&right.to_be_bytes());
    file.0
}

#[cfg(test)]
mod tests {
    use nyxara_formats::textures::font::*;

    /// Writes bits, the highest first.
    #[derive(Default)]
    struct Write(Vec<bool>);

    impl Write {
        fn put(&mut self, number: i32, count: u32) -> &mut Write {
            self.0.extend((0..count).rev().map(|bit| number >> bit & 1 == 1));
            self
        }

        fn bytes(&self) -> Vec<u8> {
            self.0.chunks(8).map(|bits| (0..8).fold(0, |byte, at| byte << 1 | bits.get(at).copied().unwrap_or(false) as u8)).collect()
        }
    }

    /// A square with one round side, 10240 units wide.
    fn letter() -> Vec<u8> {
        let mut out = Write::default();
        out.put(1, 4).put(0, 4);
        // go to 0, -10240 with the first style
        out.put(0, 1).put(0b00011, 5).put(15, 5).put(0, 15).put(-10240, 15).put(1, 1);
        // to the right, down in a bend, to the left, up
        out.put(0b11, 2).put(13, 4).put(0b00, 2).put(10240, 15);
        out.put(0b10, 2).put(13, 4).put(4000, 15).put(5120, 15).put(-4000, 15).put(5120, 15);
        out.put(0b11, 2).put(13, 4).put(0b00, 2).put(-10240, 15);
        out.put(0b11, 2).put(13, 4).put(0b01, 2).put(-10240, 15);
        out.put(0, 6);
        out.bytes()
    }

    fn movie(packed: bool) -> Vec<u8> {
        let shape = letter();
        let mut font = vec![1, 0, 0x85, 0, 5];
        font.extend(b"Menu\0");
        font.extend(2u16.to_le_bytes());
        for place in [6, 6 + shape.len(), 6 + 2 * shape.len()] { font.extend((place as u16).to_le_bytes()); }
        font.extend([&shape[..], &shape[..]].concat());
        for code in [b'B', b'A'] { font.extend(u16::from(code).to_le_bytes()); }
        for number in [16000i16, 4000, 0, 11000, 12000] { font.extend(number.to_le_bytes()); }
        let mut inside = vec![0u8, 0, 24, 1, 0];
        inside.extend((9u16 << 6 | 3).to_le_bytes());
        inside.extend([0; 3]);
        inside.extend((FONT << 6 | 63).to_le_bytes());
        inside.extend((font.len() as u32).to_le_bytes());
        inside.extend(font);
        inside.extend([0; 2]);
        let mut file = if packed { b"CFX\x08\0\0\0\0".to_vec() } else { b"GFX\x08\0\0\0\0".to_vec() };
        if packed {
            let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut out, &inside).unwrap();
            inside = out.finish().unwrap();
        }
        file.extend(inside);
        file
    }

    #[test]
    fn a_font_of_a_movie() {
        for packed in [false, true] {
            let fonts = read(&movie(packed)).unwrap();
            let font = &fonts[0];
            assert_eq!((fonts.len(), &font.title()[..], font.count(), font.up, font.down), (1, "Menu Bold", 2, 1600, 400));
            let a = &font.letters[0];
            assert_eq!((a.code, a.wide, a.outlines.len(), a.outlines[0].len()), (b'A' as u16, 1200, 1, 5));
            assert_eq!(a.outlines[0][2], Corner { x: 1424, y: 512, on: false });
        }
        let whole = movie(false);
        for length in 0..whole.len() { let _ = read(&whole[..length]); }
    }

    #[test]
    fn a_file_that_other_programs_read() {
        let file = read(&movie(false)).unwrap()[0].ttf().unwrap();
        assert_eq!((sum(&file), file.len() % 4), (0xB1B0_AFBA, 0));
        let short = |at: usize| u16::from_be_bytes([file[at], file[at + 1]]) as usize;
        let table = |name: &[u8]| (0..short(4)).map(|n| 12 + 16 * n).find(|at| &file[*at..at + 4] == name).map(|at| u32::from_be_bytes(file[at + 8..at + 12].try_into().unwrap()) as usize).unwrap();
        // A and B are one row of codes
        let map = table(b"cmap") + 12;
        assert_eq!((short(map), short(map + 6), short(map + 14), short(map + 20)), (4, 4, b'B' as usize, b'A' as usize));
        assert_eq!((short(table(b"head") + 18), short(table(b"maxp") + 4), short(table(b"hhea") + 34)), (2048, 3, 3));
        let glyph = table(b"glyf");
        assert_eq!((short(glyph), short(glyph + 6), short(glyph + 8)), (1, 1224.max(short(glyph + 6)), 1024));
        if let Ok(folder) = std::env::var("NYXARA_KEEP") { std::fs::write(std::path::Path::new(&folder).join("font.ttf"), &file).unwrap(); }
    }
}
