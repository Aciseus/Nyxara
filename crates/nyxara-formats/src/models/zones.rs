//! Jewellery, nets and other things whose picture is no picture of colours: its green is how light a place is, its red and
//! blue which of three zones it is in (none, red, blue). The colours are rows of a palette, `ped_tint_*` in `graphics.ztd` of
//! `textures.rpf` (`animal_tint_*` for the coats of animals): dark on the left, light on the right. A kit's item names the palette and the row of each zone
//! (`wardrobe::Part`). What the rows mean is in public notes on the format; this is code of our own.

use nyxara_core::Ctx;
use nyxara_core::error::{Context, Result};
use nyxara_formats::model::{self, Drawable};
use nyxara_formats::surface::{id, linear, shown, LAYERS};
use nyxara_formats::wardrobe::Part;
use nyxara_formats::{picture, texture};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

/// The palette of an item that gives rows and names none.
pub const USUAL: u32 = id("ped_tint_vstation_generic");
/// The palette of the templates items are made from: its rows 0, 0, 0 say nothing.
pub const EMPTY: u32 = id("ped_tint_generic_clean");
/// The row that stands for none.
const OFF: u8 = 255;
const SHINE: u32 = id("speculartex");

/// The rows of an item, from those of its chain (itself, its parent, …): a palette and the row of each zone. 255 everywhere
/// says "as my parent"; zeros in no palette, or in that of the templates, say nothing.
pub fn rows(chain: impl Iterator<Item = (u32, [u8; 3])>) -> Option<(u32, [u8; 3])> {
    chain.into_iter().find(|&(p, r)| r != [OFF; 3] && !(r == [0; 3] && (p == 0 || p == EMPTY))).map(|(p, r)| (if p == 0 { USUAL } else { p }, r))
}

/// Rows of linear colours.
pub struct Palette {
    wide: usize,
    colours: Vec<[f32; 3]>,
}

impl Palette {
    /// From a picture of 4 bytes a pixel, sRGB.
    fn new(wide: usize, px: &[u8]) -> Palette {
        Palette { wide, colours: px.chunks_exact(4).map(|c| [0, 1, 2].map(|k| linear(c[k] as f32 / 255.0))).collect() }
    }

    /// The colour of a row where it is as light as `v`; none when the palette has no such row (they are filled with magenta).
    fn at(&self, row: u8, v: f32) -> Option<[f32; 3]> {
        let r = self.colours.get(row as usize * self.wide..(row as usize + 1) * self.wide)?;
        if row == OFF || r.iter().all(|c| c[0] > 0.98 && c[1] < 0.02 && c[2] > 0.98) {
            return None;
        }
        // the first two and the last eight of 64 are an edge that all rows share
        let (lo, hi) = if self.wide == 64 { (2, 55) } else { (0, self.wide - 1) };
        let x = (v.clamp(0.0, 1.0) * (self.wide - 1) as f32).clamp(lo as f32, hi as f32);
        let (i, t) = (x as usize, x.fract());
        let (a, b) = (r[i], r[(i + 1).min(hi)]);
        Some([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t))
    }
}

/// The palettes of the game folder, read once.
fn palettes(ctx: &Ctx, game: &Path) -> &'static HashMap<u32, Palette> {
    static ALL: OnceLock<HashMap<u32, Palette>> = OnceLock::new();
    ALL.get_or_init(|| {
        let read = || -> Result<HashMap<u32, Palette>> {
            let (a, _) = ctx.open(&game.join("textures.rpf/textures/graphics.rpf").to_string_lossy().replace('\\', "/"))?;
            let e = a.entries.iter().find(|e| e.first > 0).context("it is empty")?;
            let all = texture::dictionary(ctx.exe.platform, &a.read(&ctx.exe, e)?, e.first as usize)?;
            let ours = |n: &str| n.starts_with("ped_tint_") || n.starts_with("animal_tint_");
            Ok(all.iter().filter(|t| ours(&t.name.to_ascii_lowercase())).filter_map(|t| {
                let i = t.picture().ok()?;
                Some((id(&t.name.to_ascii_lowercase()), Palette::new(i.width as usize, &i.rgba())))
            }).collect())
        };
        read().unwrap_or_else(|e| {
            eprintln!("the palettes: {e:#}: jewellery comes out grey");
            HashMap::new()
        })
    })
}

/// Whether a picture has zones instead of colours: red and blue are all or nothing, never both, and it is not grey.
fn has_zones(px: &[u8]) -> bool {
    let step = (px.len() / 4 / 4096).max(1);
    let (mut all, mut sharp, mut grey) = (0, 0, 0);
    for c in px.chunks_exact(4).step_by(step) {
        let end = |v: u8| !(26..=229).contains(&v);
        all += 1;
        sharp += (end(c[0]) && end(c[2]) && !(c[0] > 229 && c[2] > 229)) as usize;
        grey += (c[0].abs_diff(c[1]) < 30 && c[2].abs_diff(c[1]) < 30) as usize;
    }
    all > 0 && sharp * 100 > all * 93 && grey * 100 < all * 12
}

/// The picture in its colours; in greys where it has no rows.
fn colour(px: &mut [u8], srgb: bool, of: Option<(&Palette, [u8; 3])>) {
    let value = |v: u8| if srgb { linear(v as f32 / 255.0) } else { v as f32 / 255.0 };
    for c in px.chunks_exact_mut(4) {
        let (r, g, b) = (value(c[0]), value(c[1]), value(c[2]));
        let row = |i: usize| of.and_then(|(p, rows)| p.at(rows[i], g));
        let first = row(0).unwrap_or([g; 3]);
        let mix = |a: [f32; 3], b: Option<[f32; 3]>, t: f32| b.map_or(a, |b| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t));
        let out = mix(mix(first, row(1), r), row(2), b);
        (0..3).for_each(|k| c[k] = shown(out[k]));
    }
}

/// Whether a part is one of an animal.
pub fn is_animal(name: &str) -> bool {
    ["cra_", "crb_", "crc_", "crf_", "crm_", "crr_", "cri_"].iter().any(|k| name.starts_with(k))
}

/// Gives the drawables of `data` the colours of their zones, and the shine of metal and stones.
#[allow(clippy::too_many_arguments)]
pub fn finish(ctx: &Ctx, game: &Path, ds: &mut [Drawable], data: &[u8], virt: usize, name: &str, part: Option<Part>, stores: &mut nyxara_formats::stores::Stores) {
    let coat = is_animal(name);
    let (Ok(maps), Ok(kinds)) = (model::shader_textures(data, virt), model::shader_names(data, virt)) else { return };
    let rows = part.filter(|p| p.palette != 0).map(|p| (p.palette, p.rows));
    for (i, d) in ds.iter_mut().enumerate() {
        for k in 0..d.diffuse.len() {
            let maps = maps.get(i).and_then(|s| s.get(k));
            let Some(h) = d.diffuse[k].filter(|&h| stores.holds(h) && (part.is_some() || coat || maps.is_some_and(|m| m.iter().any(|m| m.0 == LAYERS)))) else { continue };
            let key = h.rotate_left(17) ^ rows.map_or(0, |(p, r)| (p as u64) << 24 ^ u32::from_le_bytes([r[0], r[1], r[2], 1]) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5A4F_4E45;
            let clear = kinds.get(i).and_then(|s| s.get(k)).map_or(0, |&s| {
                let holes = [id("ped_standard_cutout"), id("ped_standard_cutout_secmo"), id("ped_standard_blendshape_cutout")];
                // a net is finer than a pixel from afar: it is seen through there
                if !holes.contains(&s) { 0 } else if ["tights", "stocking", "fishnet"].iter().any(|n| d.name.contains(n)) { 2 } else { 1 }
            });
            if !stores.made(key) {
                let Some((w, high, mut px, srgb)) = stores.pixels(h) else { continue };
                // the coat of an animal has soft edges and places in both zones: it is known by not being stored as colours
                if !(coat && !srgb) && !has_zones(&px) {
                    continue;
                }
                let all = palettes(ctx, game);
                colour(&mut px, srgb, rows.and_then(|(p, r)| Some((all.get(&p)?, r))));
                if clear == 0 {
                    px.chunks_exact_mut(4).for_each(|c| c[3] = 255);
                }
                let Ok(png) = picture::quick_png(w, high, &px) else { continue };
                stores.make(key, png);
            }
            d.diffuse[k] = Some(key);
            d.shine.resize(d.diffuse.len(), None);
            d.clear.resize(d.diffuse.len(), 0);
            d.clear[k] = clear;
            // red of the other picture is how much of a metal it is, green how rough
            if let Some(s) = maps.and_then(|m| m.iter().find(|m| m.0 == SHINE)).map(|m| m.1) {
                let key = s.rotate_left(29) ^ 0x5348_494E;
                if !stores.made(key) {
                    let Some((w, high, mut px, _)) = stores.pixels(s) else { continue };
                    px.chunks_exact_mut(4).for_each(|c| (c[0], c[2], c[3]) = (255, c[0], 255));
                    let Ok(png) = picture::quick_png(w, high, &px) else { continue };
                    stores.make(key, png);
                }
                d.shine[k] = Some(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::zones::*;

    #[test]
    fn the_palettes_are_named_by_their_joaat() {
        assert_eq!((USUAL, EMPTY), (0x0531_7603, 0xA7C8_D8E0));
    }

    #[test]
    fn rows_come_from_the_first_that_says_something() {
        let all = |l: &[(u32, [u8; 3])]| rows(l.iter().copied());
        assert_eq!(all(&[(0, [255; 3]), (EMPTY, [0; 3]), (0, [0; 3]), (0, [4, 5, 6])]), Some((USUAL, [4, 5, 6])));
        assert_eq!(all(&[(9, [0; 3]), (0, [4, 5, 6])]), Some((9, [0; 3])));
        assert_eq!(all(&[(0, [255; 3])]), None);
    }

    #[test]
    fn each_zone_has_the_colour_of_its_row() {
        // three rows of 64: black to red, black to green, black to blue, and one that is not there
        let px: Vec<u8> = (0..4 * 64).flat_map(|i| {
            let (row, v) = (i / 64, (i % 64 * 4) as u8);
            if row == 3 { [255, 0, 255, 255] } else { [0, 1, 2, 3].map(|k| if k == 3 { 255 } else if k == row { v } else { 0 }) }
        }).collect();
        let p = Palette::new(64, &px);
        let zones = [0, 128, 0, 255, 255, 128, 0, 255, 0, 128, 255, 9];
        assert!(has_zones(&zones) && !has_zones(&[200, 180, 160, 255]) && !has_zones(&[0, 0, 0, 255]) && !has_zones(&[255; 4]));
        let mut got = zones;
        colour(&mut got, false, Some((&p, [0, 1, 2])));
        let top = |c: &[u8]| (0..3).max_by_key(|&k| c[k]).unwrap();
        assert_eq!((top(&got), top(&got[4..]), top(&got[8..]), got[11]), (0, 1, 2, 9));
        assert_eq!((got[1], got[2]), (0, 0));
        // without rows, and with one that is not there, it is grey
        for of in [None, Some((&p, [3, 3, 3]))] {
            let mut got = zones;
            colour(&mut got, false, of);
            assert!(got.chunks(4).all(|c| c[0] == c[1] && c[1] == c[2] && c[0] > 100));
        }
    }
}
