//! The words on road signs and shop fronts. Each letter is a small sheet, and its shader has a picture with all letters of a script.
//! That picture has no colours: it says how far each point is from the edge of a letter, one half being the edge itself, so
//! that letters are sharp at any size. Shown as it is, each letter would be a box. This makes a picture of the letters themselves.

use nyxara_formats::model::{self, drawn, Drawable, NO_TEXTURE};
use nyxara_formats::picture;
use nyxara_formats::stores::Stores;

/// The picture with the distances. What the name behind this hash is, is unknown; looking at the picture showed what it has.
const DISTANCES: u32 = 0xCDAB_98A0;
/// How many times larger the picture of the letters is, on each side.
const LARGER: usize = 2;
/// How fast a letter ends at its edge.
const STEEP: f32 = 8.0;

/// How much of a letter is at each point, from the distances of a picture that is `width` points wide.
fn letters(distances: &[u8], width: usize, height: usize) -> Vec<u8> {
    let at = |x: usize, y: usize| f32::from(distances[y.min(height - 1) * width + x.min(width - 1)]) / 255.0;
    let place = |number: usize| {
        let place = ((number as f32 + 0.5) / LARGER as f32 - 0.5).max(0.0);
        (place as usize, place.fract())
    };
    (0..width * height * LARGER * LARGER).map(|number| {
        let ((x, right), (y, down)) = (place(number % (width * LARGER)), place(number / (width * LARGER)));
        let row = |y: usize| at(x, y) * (1.0 - right) + at(x + 1, y) * right;
        let distance = row(y) * (1.0 - down) + row(y + 1) * down;
        (((distance - 0.5) * STEEP + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
    }).collect()
}

/// Gives the letters of a model their picture, `contents` being its file.
pub fn write(drawables: &mut [Drawable], contents: &[u8], first: usize, stores: &mut Stores) {
    let maps = model::shader_textures(contents, first).unwrap_or_default();
    for (drawable, shaders) in drawables.iter_mut().zip(maps) {
        for (shader, maps) in shaders.iter().enumerate().take(drawable.diffuse.len()) {
            let distances = maps.iter().find(|map| map.0 == DISTANCES && map.1 != NO_TEXTURE).map(|map| map.1);
            let Some(hash) = distances.filter(|_| drawable.clear.get(shader) == Some(&drawn::LAID)) else { continue };
            let new = hash.rotate_left(17) ^ 0x5E17_7E25;
            if !stores.made(new) {
                let Some((width, height, bytes, _)) = stores.pixels(hash).filter(|picture| picture.0.min(picture.1) > 1) else { continue };
                let (width, height) = (width as usize, height as usize);
                let distances: Vec<u8> = bytes.iter().step_by(4).copied().collect();
                let there: Vec<u8> = letters(&distances, width, height).into_iter().flat_map(|there| [255, 255, 255, there]).collect();
                let Ok(png) = picture::quick_png((width * LARGER) as u32, (height * LARGER) as u32, &there) else { continue };
                stores.make(new, png);
            }
            drawable.diffuse[shader] = Some(new);
        }
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::lettering::*;

    #[test]
    fn a_letter_is_where_the_distance_is_more_than_half() {
        // a stroke down the middle of a picture with 8 by 2 points
        let row = [0, 60, 120, 200, 200, 120, 60, 0];
        let there = letters(&[row, row].concat(), 8, 2);
        assert_eq!(there.len(), 8 * 2 * LARGER * LARGER);
        let line = &there[..16];
        assert_eq!((line[0], line[7], line[8], line[15]), (0, 255, 255, 0));
        // it ends within a point or two, and is the same on both sides
        assert!(line.iter().filter(|there| !matches!(there, 0 | 255)).count() <= 6);
        assert!(line.iter().eq(line.iter().rev()) && there[..16] == there[48..]);
    }
}
