//! Pictures as rows of pixels, and as PNG files.

use nyxara_core::error::{bail, Context, Result};
use png::{BitDepth, ColorType, Compression, Transformations};
use std::io::Cursor;

/// What a pixel consists of. Numbers of 16 bits have their lowest byte first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pixel {
    /// Red, green, blue and alpha, 8 bits each.
    Rgba8,
    /// The same with 16 bits each.
    Rgba16,
    /// One brightness of 16 bits.
    Grey16,
}

impl Pixel {
    pub fn channels(self) -> usize {
        if self == Pixel::Grey16 { 1 } else { 4 }
    }

    /// The bytes of a channel.
    fn depth(self) -> usize {
        if self == Pixel::Rgba8 { 1 } else { 2 }
    }

    pub fn bytes(self) -> usize {
        self.channels() * self.depth()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixel: Pixel,
    pub bytes: Vec<u8>,
}

fn encode(size: (u32, u32), color: ColorType, depth: BitDepth, compression: Compression, bytes: &[u8]) -> Result<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, size.0, size.1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    writer.finish()?;
    Ok(file)
}

/// A PNG file of pixels with 8 bits a channel.
pub fn png_file(width: u32, height: u32, color: ColorType, bytes: &[u8]) -> Result<Vec<u8>> {
    encode((width, height), color, BitDepth::Eight, Compression::default(), bytes)
}

/// A PNG file of pixels with red, green, blue and alpha that is made fast, not small: it is only shown.
pub fn quick_png(width: u32, height: u32, bytes: &[u8]) -> Result<Vec<u8>> {
    encode((width, height), ColorType::Rgba, BitDepth::Eight, Compression::Fast, bytes)
}

impl Picture {
    /// Reads a PNG file. Pixels keep their 16 bits; brightness alone is kept as such with 16 bits only.
    pub fn read(file: &[u8]) -> Result<Picture> {
        const NO_PNG: &str = "this is no complete PNG file; another program may have saved it as JPEG or WebP";
        let mut decoder = png::Decoder::new(Cursor::new(file));
        decoder.set_transformations(Transformations::EXPAND);
        let mut reader = decoder.read_info().context(NO_PNG)?;
        let mut bytes = vec![0; reader.output_buffer_size().context("the picture is too large")?];
        let frame = reader.next_frame(&mut bytes).context(NO_PNG)?;
        bytes.truncate(frame.buffer_size());

        let long = frame.bit_depth == BitDepth::Sixteen;
        // a PNG has the highest byte first
        if long {
            bytes.chunks_exact_mut(2).for_each(|number| number.swap(0, 1));
        }
        let pixel = match (long, frame.color_type) {
            (true, ColorType::Grayscale) => Pixel::Grey16,
            (true, _) => Pixel::Rgba16,
            (false, _) => Pixel::Rgba8,
        };
        // where red, green, blue and alpha are; behind the end stands for the most there can be
        let from = match frame.color_type {
            ColorType::Grayscale if long => return Ok(Picture { width: frame.width, height: frame.height, pixel, bytes }),
            ColorType::Grayscale => [0, 0, 0, 1],
            ColorType::GrayscaleAlpha => [0, 0, 0, 1],
            ColorType::Rgb | ColorType::Rgba => [0, 1, 2, 3],
            other => bail!("PNG files with {other:?} colours cannot be read"),
        };
        let depth = pixel.depth();
        let mut out = Vec::with_capacity(frame.width as usize * frame.height as usize * pixel.bytes());
        for old in bytes.chunks_exact(frame.color_type.samples() * depth) {
            for channel in from {
                out.extend_from_slice(old.get(channel * depth..(channel + 1) * depth).unwrap_or(&[0xFF; 2][..depth]));
            }
        }
        Ok(Picture { width: frame.width, height: frame.height, pixel, bytes: out })
    }

    /// The first `channels` channels as a PNG file: 1 is brightness, 3 are colours, 4 have alpha too.
    pub fn png(&self, channels: usize) -> Result<Vec<u8>> {
        let color = match channels {
            1 => ColorType::Grayscale,
            3 => ColorType::Rgb,
            4 => ColorType::Rgba,
            _ => bail!("no PNG file has {channels} channels like these"),
        };
        let mut bytes: Vec<u8> = if channels == self.pixel.channels() {
            self.bytes.clone()
        } else {
            self.bytes.chunks_exact(self.pixel.bytes()).flat_map(|pixel| &pixel[..channels * self.pixel.depth()]).copied().collect()
        };
        let depth = if self.pixel.depth() == 2 {
            bytes.chunks_exact_mut(2).for_each(|number| number.swap(0, 1));
            BitDepth::Sixteen
        } else {
            BitDepth::Eight
        };
        encode((self.width, self.height), color, depth, Compression::default(), &bytes)
    }

    /// The pixels as red, green, blue and alpha with 8 bits each.
    pub fn rgba(&self) -> Vec<u8> {
        match self.pixel {
            Pixel::Rgba8 => self.bytes.clone(),
            Pixel::Rgba16 => self.bytes.iter().skip(1).step_by(2).copied().collect(),
            Pixel::Grey16 => self.bytes.chunks_exact(2).flat_map(|grey| [grey[1], grey[1], grey[1], 0xFF]).collect(),
        }
    }

    /// For each channel the least, the most and the middle there is, from 0 to 1.
    pub fn numbers(&self) -> Vec<[f32; 3]> {
        let (channels, depth) = (self.pixel.channels(), self.pixel.depth());
        let most = if depth == 1 { 255.0 } else { 65535.0 };
        let mut all = vec![(u32::MAX, 0u32, 0u64); channels];
        for pixel in self.bytes.chunks_exact(self.pixel.bytes()) {
            for (one, bytes) in all.iter_mut().zip(pixel.chunks_exact(depth)) {
                let number = bytes.iter().rev().fold(0, |sum, &byte| sum << 8 | u32::from(byte));
                *one = (one.0.min(number), one.1.max(number), one.2 + u64::from(number));
            }
        }
        let pixels = (self.bytes.len() / self.pixel.bytes()).max(1) as f64;
        all.into_iter().map(|(low, high, sum)| [low.min(high) as f32 / most, high as f32 / most, (sum as f64 / pixels) as f32 / most]).collect()
    }

    /// The same picture with half the width and height. A pixel is the middle of four; where there is no fourth, the
    /// last ones count twice.
    pub fn halved(&self) -> Picture {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let size = self.pixel.bytes();
        let pixel = |x: u32, y: u32| {
            let at = (y.min(self.height - 1) as usize * self.width as usize + x.min(self.width - 1) as usize) * size;
            &self.bytes[at..at + size]
        };
        let mut bytes = Vec::with_capacity(width as usize * height as usize * size);
        for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (2 * x, 2 * y))) {
            let four = [pixel(x, y), pixel(x + 1, y), pixel(x, y + 1), pixel(x + 1, y + 1)];
            if self.pixel.depth() == 1 {
                bytes.extend((0..size).map(|at| ((four.iter().map(|pixel| pixel[at] as u32).sum::<u32>() + 2) / 4) as u8));
            } else {
                for at in (0..size).step_by(2) {
                    let sum: u32 = four.iter().map(|pixel| u16::from_le_bytes([pixel[at], pixel[at + 1]]) as u32).sum();
                    bytes.extend((((sum + 2) / 4) as u16).to_le_bytes());
                }
            }
        }
        Picture { width, height, pixel: self.pixel, bytes }
    }
}

#[cfg(test)]
pub mod tests {
    use nyxara_formats::textures::picture::*;
    use std::path::PathBuf;

    /// What a folder for tests can have besides plain files.
    pub trait Drawn {
        /// A square picture of one colour.
        fn picture(&self, name: &str, side: u32, colour: [u8; 4]) -> PathBuf;
    }

    impl Drawn for nyxara_core::testing::Folder {
        fn picture(&self, name: &str, side: u32, colour: [u8; 4]) -> PathBuf {
            let picture = Picture { width: side, height: side, pixel: Pixel::Rgba8, bytes: colour.repeat((side * side) as usize) };
            self.file(name, &picture.png(4).unwrap())
        }
    }

    #[test]
    fn png_files_come_back() {
        for (pixel, bytes) in [(Pixel::Rgba8, 4), (Pixel::Rgba16, 8), (Pixel::Grey16, 2)] {
            let picture = Picture { width: 3, height: 2, pixel, bytes: (0..6 * bytes).map(|at| (at * 5) as u8).collect() };
            assert_eq!(Picture::read(&picture.png(pixel.channels()).unwrap()).unwrap(), picture);
            assert!(picture.png(2).is_err());
        }
        // what is left out is as bright as can be, brightness counts for all colours
        let picture = Picture { width: 1, height: 1, pixel: Pixel::Rgba8, bytes: vec![1, 2, 3, 4] };
        assert_eq!(Picture::read(&picture.png(3).unwrap()).unwrap().bytes, [1, 2, 3, 255]);
        assert_eq!(Picture::read(&picture.png(1).unwrap()).unwrap().bytes, [1, 1, 1, 255]);
        assert!(format!("{:#}", Picture::read(b"\x89PNG\r\n").unwrap_err()).contains("no complete PNG"));
    }

    #[test]
    fn numbers_of_a_picture() {
        let picture = Picture { width: 2, height: 1, pixel: Pixel::Rgba8, bytes: vec![0, 255, 51, 255, 255, 255, 153, 255] };
        assert_eq!(picture.numbers(), [[0.0, 1.0, 0.5], [1.0, 1.0, 1.0], [0.2, 0.6, 0.4], [1.0, 1.0, 1.0]]);
        assert_eq!(Picture { width: 1, height: 1, pixel: Pixel::Grey16, bytes: vec![0xFF, 0xFF] }.numbers(), [[1.0, 1.0, 1.0]]);
        assert_eq!(Picture { width: 0, height: 0, pixel: Pixel::Rgba8, bytes: vec![] }.numbers(), [[0.0; 3]; 4]);
    }

    #[test]
    fn halves_and_plain_pixels() {
        let picture = Picture { width: 3, height: 1, pixel: Pixel::Grey16, bytes: [10u16, 21, 500].map(u16::to_le_bytes).concat() };
        assert_eq!(picture.halved(), Picture { width: 1, height: 1, pixel: Pixel::Grey16, bytes: vec![16, 0] });
        assert_eq!(picture.rgba()[8..], [1, 1, 1, 255]);
        let picture = Picture { width: 2, height: 2, pixel: Pixel::Rgba8, bytes: (0..16).collect() };
        assert_eq!(picture.halved().bytes, [6, 7, 8, 9]);
    }
}
