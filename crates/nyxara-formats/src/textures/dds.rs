//! DDS files: textures with all their levels as they are, which image programs for games read and write.
//!
//! Such a file has a header of 128 bytes, in which the format is four letters. `DX10` stands for a second header of 20
//! bytes with the format's number (DXGI). Then come the pictures, each with its levels.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::value;
use nyxara_formats::texture::{format_name, linear, Sort, Texture};

/// Where things are in the header.
const HEIGHT: usize = 12;
const WIDTH: usize = 16;
const LEVELS: usize = 28;
const PIXELS: usize = 80;
const LETTERS: usize = 84;
const SORTS: usize = 112;
const HEADER: usize = 128;
const LONG_HEADER: usize = 148;

/// Says that the format is given by letters.
const BY_LETTERS: u32 = 4;
const CUBE: u32 = 0x200;
const VOLUME: u32 = 0x20_0000;

/// The formats that have letters of their own. Those that are no letters are numbers of Direct3D 9.
const BY_NAME: [(&[u8; 4], u32); 13] = [
    (b"DXT1", 71), (b"DXT3", 74), (b"DXT5", 77), (b"ATI1", 80), (b"BC4U", 80), (b"BC4S", 81), (b"ATI2", 83), (b"BC5U", 83), (b"BC5S", 84),
    (&[111, 0, 0, 0], 54), (&[112, 0, 0, 0], 34), (&[113, 0, 0, 0], 10), (&[114, 0, 0, 0], 41),
];

/// A file with one flat picture.
pub struct Dds<'a> {
    pub width: u32,
    pub height: u32,
    levels: u32,
    dxgi: u32,
    pixels: &'a [u8],
}

const ADVICE: &str = "save it as DDS with a DX10 header, or give a PNG file";

impl Dds<'_> {
    pub fn read(file: &[u8]) -> Result<Dds<'_>> {
        ensure!(file.starts_with(b"DDS ") && file.len() >= HEADER, "this is no complete DDS file; {ADVICE}");
        let number = |at: usize| value::<u32>(file, at).unwrap_or(0);
        ensure!(number(PIXELS) & BY_LETTERS != 0, "the DDS file gives its format by the bits of the colours; {ADVICE}");
        ensure!(number(SORTS) & (CUBE | VOLUME) == 0, "the DDS file is a cube or a volume, not a single picture");
        let letters: [u8; 4] = value(file, LETTERS).unwrap_or_default();
        let (dxgi, start) = if &letters == b"DX10" {
            ensure!(file.len() >= LONG_HEADER, "the DDS file ends in its header");
            // the number of its dimensions and one, a mark for cubes, the number of pictures
            ensure!(number(132) == 3 && number(136) & 4 == 0 && number(140) <= 1, "the DDS file has several pictures, or a cube or a volume");
            (number(HEADER), LONG_HEADER)
        } else {
            let known = BY_NAME.iter().find(|name| *name.0 == letters);
            let (_, dxgi) = known.with_context(|| format!("the DDS file has a format that is not known, {}; {ADVICE}", letters.escape_ascii()))?;
            // some programs write the second header without saying so, and the picture would be read 20 bytes off
            ensure!(linear(number(HEADER)) != *dxgi || number(132) != 3 || number(140) != 1, "the DDS file has a DX10 header but says it is {}; {ADVICE}", letters.escape_ascii());
            (*dxgi, HEADER)
        };
        Ok(Dds { width: number(WIDTH), height: number(HEIGHT), levels: number(LEVELS).max(1), dxgi, pixels: &file[start..] })
    }

    /// The levels, if they are such as `texture` has.
    pub fn levels_for(&self, texture: &Texture) -> Result<Vec<Vec<u8>>> {
        let own = texture.format.dds;
        ensure!(
            (self.width, self.height) == (texture.width, texture.height) && linear(self.dxgi) == linear(own),
            "the DDS file has {} x {} pixels in the format {}, but {} has {} x {} in the format {}: save it like that, or give a PNG file",
            self.width, self.height, format_name(self.dxgi), texture.name, texture.width, texture.height, format_name(own)
        );
        let element = texture.format.element.with_context(|| format!("the format {} is not known", format_name(own)))?;
        let mut rest = self.pixels;
        (0..self.levels.min(texture.levels)).map(|level| {
            let [wide, high] = [self.width, self.height].map(|side| (side >> level).max(1).div_ceil(if texture.format.blocks { 4 } else { 1 }) as usize);
            let (rows, after) = rest.split_at_checked(wide * high * element).with_context(|| format!("the DDS file ends in level {level}"))?;
            rest = after;
            Ok(rows.to_vec())
        }).collect()
    }
}

/// A file with these pictures, each a list of levels, that are such as `texture` has.
pub fn write(texture: &Texture, pictures: &[Vec<Vec<u8>>]) -> Vec<u8> {
    let first = &pictures[0];
    let (count, levels) = (pictures.len() as u32, first.len() as u32);
    let (cube, volume) = (texture.sort == Sort::Cube && count % 6 == 0, texture.sort == Sort::Volume);
    let when = |condition: bool, bits: u32| if condition { bits } else { 0 };
    let row = if texture.format.blocks { first[0].len() } else { first[0].len() / texture.height.max(1) as usize };

    let mut header = [0u32; LONG_HEADER / 4];
    let mut put = |at: usize, number: u32| header[at / 4] = number;
    put(0, u32::from_le_bytes(*b"DDS "));
    put(4, 124);
    // what is given: the size, the format, the number of levels, and the bytes of a row or of all blocks
    put(8, 0x2_1007 | if texture.format.blocks { 0x8_0000 } else { 8 } | when(volume, 0x80_0000));
    put(HEIGHT, texture.height);
    put(WIDTH, texture.width);
    put(20, row as u32);
    put(24, when(volume, count));
    put(LEVELS, levels);
    put(76, 32);
    put(PIXELS, BY_LETTERS);
    put(LETTERS, u32::from_le_bytes(*b"DX10"));
    put(108, 0x1000 | when(levels > 1 || count > 1, 8) | when(levels > 1, 0x40_0000));
    put(SORTS, when(cube, CUBE | 0xFC00) | when(volume, VOLUME));
    put(HEADER, texture.format.dds);
    put(132, if volume { 4 } else { 3 });
    put(136, when(cube, 4));
    put(140, if cube { count / 6 } else if volume { 1 } else { count });

    let mut file: Vec<u8> = header.iter().flat_map(|number| number.to_le_bytes()).collect();
    pictures.iter().flatten().for_each(|level| file.extend_from_slice(level));
    file
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::Put;
    use nyxara_formats::texture::tests::{blank, noisy};
    use nyxara_formats::textures::dds::*;

    /// The same file with only the first header.
    fn short(file: &[u8], letters: &[u8; 4]) -> Vec<u8> {
        let mut file = [&file[..HEADER], &file[LONG_HEADER..]].concat();
        file.put(LETTERS, letters);
        file
    }

    #[test]
    fn levels_go_out_and_come_back() {
        for (dxgi, letters) in [(71, Some(b"DXT1")), (77, Some(b"DXT5")), (83, Some(b"ATI2")), (10, Some(&[113, 0, 0, 0])), (28, None), (99, None), (95, None)] {
            let texture = noisy(dxgi, 64, 32, 6);
            let levels = texture.all_levels().unwrap();
            let file = write(&texture, std::slice::from_ref(&levels));
            assert_eq!(file.len(), LONG_HEADER + levels.iter().map(Vec::len).sum::<usize>());
            for file in [Some(file.clone()), letters.map(|letters| short(&file, letters))].into_iter().flatten() {
                assert!(Dds::read(&file).unwrap().levels_for(&texture).unwrap() == levels, "{dxgi}");
                let mut other = blank(dxgi, 64, 32, 6);
                let mut data = other.data.clone();
                assert!(other.replace_levels(&mut data, &levels).unwrap());
                other.data = data.clone();
                assert!(other.all_levels().unwrap() == levels && !other.replace_levels(&mut data, &levels).unwrap());
            }
        }
    }

    #[test]
    fn missing_levels_are_made() {
        let texture = noisy(28, 64, 64, 7);
        let levels = texture.all_levels().unwrap();
        let mut data = texture.data.clone();
        assert!(texture.replace_levels(&mut data, &levels[..2]).unwrap());
        let new = Texture { data, ..texture.clone() }.all_levels().unwrap();
        let third = nyxara_formats::texture::decode(28, 32, 32, levels[1].clone()).unwrap().halved();
        assert!(new[..2] == levels[..2] && new[2] == third.bytes && new[3] == third.halved().bytes);
        // of these floats no smaller ones are made
        let texture = noisy(10, 64, 64, 7);
        let error = texture.replace_levels(&mut texture.data.clone(), &texture.all_levels().unwrap()[..2]).unwrap_err();
        assert!(format!("{error:#}").contains("has 7 levels, only 2 are given"), "{error:#}");
    }

    #[test]
    fn what_is_refused() {
        let texture = noisy(71, 64, 64, 2);
        let levels = texture.all_levels().unwrap();
        let file = write(&texture, std::slice::from_ref(&levels));
        let error = |file: &[u8]| match Dds::read(file).and_then(|dds| dds.levels_for(&texture)) {
            Ok(_) => String::new(),
            Err(error) => format!("{error:#}"),
        };
        let changed = |at: usize, number: u32| {
            let mut file = file.clone();
            file.put(at, number.to_le_bytes());
            error(&file)
        };
        assert_eq!(changed(HEADER, 72), "");
        for (at, number, part) in [
            (0, 0, "no complete DDS"), (PIXELS, 0x40, "bits of the colours"), (SORTS, CUBE, "a cube"), (140, 2, "several"), (LETTERS, 7, "not known"),
            (WIDTH, 32, "blank has 64 x 64 in the format BC1_UNORM"), (HEADER, 98, "BC7_UNORM"), (LETTERS, u32::from_le_bytes(*b"DXT1"), "says it is DXT1"),
        ] {
            assert!(changed(at, number).contains(part), "{}", changed(at, number));
        }
        assert!(error(&file[..file.len() - 1]).contains("ends in level 1") && error(&file[..100]).contains("no complete"));
        // cubes and several pictures say so
        let cube = Texture { sort: Sort::Cube, ..texture.clone() };
        let numbers = |file: &[u8]| [SORTS, 132, 136, 140].map(|at| value::<u32>(file, at).unwrap());
        assert_eq!(numbers(&write(&cube, &vec![levels.clone(); 12])), [0xFE00, 3, 4, 2]);
        assert_eq!(numbers(&write(&texture, &vec![levels.clone(); 5])), [0, 3, 0, 5]);
        assert_eq!(numbers(&write(&Texture { sort: Sort::Volume, ..texture.clone() }, &vec![levels[..1].to_vec(); 5])), [VOLUME, 4, 0, 1]);
    }
}
