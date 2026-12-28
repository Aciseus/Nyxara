//! Pictures made smaller, for covers, profile pictures and previews.

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use nyxara_core::error::{anyhow, Result};
use nyxara_manager::disk::{self, About};
use nyxara_manager::util::{self, token};
use std::io::Cursor;
use std::path::Path;

/// No picture needs more memory than this, however large it says it is.
const MOST_MEMORY: u64 = 1 << 30;

/// A picture as it is meant to be seen: a photo of a phone carries how it was held.
pub fn open(data: &[u8]) -> Result<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    let wrong = |_| anyhow!("That picture could not be read.");
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(wrong)?;
    let turned = decoder.orientation().map_err(wrong)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(wrong)?;
    picture.apply_orientation(turned);
    Ok(picture)
}

/// Save a picture with no side longer than `most`, as .jpg or .png. The file is there whole or not at all.
pub fn shrink(data: &[u8], target: &Path, most: u32) -> Result<()> {
    let mut picture = open(data)?;
    if picture.width().max(picture.height()) > most {
        picture = picture.resize(most, most, FilterType::Triangle);
    }
    save(&picture, target)
}

pub fn save(picture: &DynamicImage, target: &Path) -> Result<()> {
    disk::make_parent(target)?;
    let fresh = target.with_file_name(format!("{}.{}.new", disk::name(target), token(6)));
    let made = (|| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&fresh).about(&fresh)?);
        if disk::ending(target) == ".jpg" {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&picture.to_rgb8())?;
        } else {
            picture.write_to(&mut out, ImageFormat::Png)?;
        }
        std::io::Write::flush(&mut out).about(&fresh)?;
        drop(out);
        util::replace_with(&fresh, target)
    })();
    if made.is_err() { let _ = disk::remove(&fresh); }
    made
}

#[cfg(test)]
mod tests {
    use nyxara_manager::pictures::*;

    #[test]
    fn pictures_fit_and_keep_their_shape() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-pictures").unwrap();
        let mut data = Vec::new();
        DynamicImage::new_rgba8(400, 100).write_to(&mut Cursor::new(&mut data), ImageFormat::Png).unwrap();
        for (name, most, size) in [("a.png", 200, (200, 50)), ("b.jpg", 100, (100, 25)), ("c.png", 900, (400, 100))] {
            shrink(&data, &holder.join(name), most).unwrap();
            assert_eq!(image::image_dimensions(holder.join(name)).unwrap(), size);
        }
        assert!(shrink(b"no picture", &holder.join("d.png"), 10).is_err());
        assert_eq!(disk::list(&*holder).unwrap().len(), 3);
    }
}
