//! Hair that is painted on the skin: the roots on the scalp under the strands, stubble, the shade of a beard, the brows and the
//! hair on a body. The strands of `hair.rs` stand on it; short hair and stubble are little else.
//!
//! `data.rpf/data/metadata/pedskinappearance` has 642 layers (record 0x7FC56571) in 576 sets of up to four (0x1E875C1C). A set
//! is called like the part it belongs to (joaat of its name without `_full`), which a kit's item also says (`TAG`). A layer has
//! three pictures: where hair is (green), which way it lies there (red and green), and strokes that repeat (red: which of two
//! colours, blue: how solid); two numbers between which the first goes from none to all, how much the strokes break that up, how
//! many cells the skin is cut in, how fine the strokes are in one, and how solid the whole is. It lies on UV set 3 of a skin
//! (the third, a face or a body) or 4 (the top of a head), and says which part of a body it is for.
//!
//! The strokes of a cell are turned the way hair lies in its middle, and moved by chance. Cells are triangles whose corners
//! share them, so that no edge shows: known as hex tiling. The two colours are those of the hair's preset, which are stored
//! linear; the presets that are white there (87 of 121) get the roots of the strands' own.
//!
//! Most faces have a grey map for a picture, and some none that this game folder holds: those get the tone of the hands first, so
//! that hair is not tinted along with the skin.
//!
//! Which values these are and how they are put together was found from the game's files and public notes on what
//! the shader of a head does; this is code of our own. Not drawn: the relief of the strokes.

use nyxara_core::Ctx;
use nyxara_core::error::{Context, Result};
use nyxara_formats::hair::Dye;
use nyxara_formats::model::{Drawable, Geometry};
use nyxara_formats::stores::Stores;
use nyxara_formats::surface::{id, linear, places, shown, Sheet};
use nyxara_formats::{picture::{quick_png, Picture as Image}, pso};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// What a kit's item says its set is.
pub const TAG: u32 = 0x023E_5A2F;

const LAYER: u32 = 0x7FC5_6571;
const SET: u32 = 0x1E87_5C1C;
const PRESET: u32 = 0x6F03_DD54;
const PRESETS: u32 = 0xCB83_80C7;
const PICTURE: u32 = 0xFD0B_85D1;
/// The four places of a set, of layers and of presets alike.
const FOUR: [u32; 4] = [0x115F_F942, 0xB308_B4A8, 0xC13C_74B5, 0xEDA9_786C];
const NAME: u32 = id("name");
/// The widest and highest a painted picture gets.
const MOST: usize = 2048;

/// The part of a body a layer is for.
pub const HEAD: u8 = 0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    /// Where hair is, which way it lies, and the strokes.
    pictures: [u64; 3],
    /// Of the first picture: where hair starts, and where it is all there.
    from: f32,
    to: f32,
    /// How much the strokes break it up.
    broken: f32,
    cells: f32,
    fine: f32,
    strength: f32,
    /// On the fourth UV set, not the third.
    top: bool,
    /// The strokes are turned over where hair lies towards +x: from left to right, from top to bottom.
    turned: [bool; 2],
    pub place: u8,
    /// Which of the four colours of the hair it has.
    colour: usize,
}

/// A layer and its two colours, linear.
pub type Coat = (Layer, [[f32; 3]; 2]);

#[derive(Default)]
pub struct Roots {
    sets: HashMap<u32, Vec<Layer>>,
    /// The two colours of each of the four in a preset set; none where they are left white.
    colours: HashMap<u32, [Option<[[f32; 3]; 2]>; 4]>,
}

fn four<const N: usize>(b: &[u8], o: usize) -> Option<[u8; N]> {
    b.get(o..o + N)?.try_into().ok()
}

impl Roots {
    /// Of the game folder, read once; without the file there is nothing to paint.
    pub fn of(ctx: &Ctx, game: &Path) -> &'static Roots {
        static ALL: OnceLock<Roots> = OnceLock::new();
        ALL.get_or_init(|| {
            let read = || -> Result<Roots> {
                let (a, e) = ctx.open(&game.join(format!("data.rpf/data/metadata/pedskinappearance{}", ctx.exe.platform.ext("mt"))).to_string_lossy().replace('\\', "/"))?;
                let e = e.context("it is an archive")?;
                Roots::read(&pso::Layout::any(&a.read(&ctx.exe, &e)?, e.first as usize)?)
            };
            read().unwrap_or_else(|e| {
                eprintln!("the roots of hair: {e:#}: skin comes out bare");
                Roots::default()
            })
        })
    }

    fn read(l: &pso::Layout) -> Result<Roots> {
        let need = |c, n| l.place(c, n).with_context(|| format!("a file of another form: {c:08X} has no {n:08X}"));
        let (hash, on) = (need(PICTURE, NAME)?, need(PICTURE, 0x9105_3A31)?);
        let u32_at = |r: &[u8], o: usize| four(r, o).map_or(0, u32::from_le_bytes);
        let yes = |r: &[u8], o: usize| r.get(o).is_some_and(|&b| b != 0);
        let name = need(LAYER, NAME)?;
        let pictures = [need(LAYER, 0xFAF8_F32F)?, need(LAYER, 0x3395_C260)?, need(LAYER, 0x3804_9C16)?];
        let numbers = [need(LAYER, 0x03A9_E780)?, need(LAYER, 0x0A43_BED0)?, need(LAYER, 0xEF27_74FE)?, need(LAYER, 0xA025_B3E6)?, need(LAYER, 0x8391_6844)?, need(LAYER, 0xDC78_6517)?];
        let (top, turned, place) = (need(LAYER, 0xE7B3_7FD7)?, [need(LAYER, 0xD709_6B7A)?, need(LAYER, 0xBC50_3608)?], need(LAYER, 0x229A_C1BF)?);
        let layers: HashMap<u32, Layer> = l.records(LAYER).filter_map(|r| {
            // the game leaves out a layer that lacks one of the three
            let [a, b, c] = pictures.map(|o| if yes(r, o + on) { four(r, o + hash).map_or(0, u64::from_le_bytes) } else { 0 });
            let [from, to, broken, cells, fine, strength] = numbers.map(|o| four(r, o).map_or(0.0, f32::from_le_bytes));
            let good = [a, b, c].iter().all(|&h| h != 0) && [from, to, broken, cells, fine, strength].iter().all(|v| v.is_finite()) && cells > 0.0;
            good.then(|| (u32_at(r, name), Layer { pictures: [a, b, c], from, to, broken, cells, fine, strength, top: yes(r, top), turned: turned.map(|o| yes(r, o)), place: r.get(place).copied().unwrap_or(0), colour: 0 }))
        }).collect();
        // a set and a preset set are alike: four places, in each a structure that begins with a name
        let sets = |class: u32| -> Result<Vec<(u32, [u32; 4])>> {
            let name = need(class, NAME)?;
            let at = [need(class, FOUR[0])?, need(class, FOUR[1])?, need(class, FOUR[2])?, need(class, FOUR[3])?];
            Ok(l.records(class).map(|r| (u32_at(r, name), at.map(|o| u32_at(r, o)))).collect())
        };
        let mut out = Roots::default();
        for (name, four) in sets(SET)? {
            let own: Vec<Layer> = four.iter().enumerate().filter_map(|(i, n)| layers.get(n).map(|l| Layer { colour: i, ..*l })).collect();
            if !own.is_empty() {
                out.sets.insert(name, own);
            }
        }
        let (name, first, second, white) = (need(PRESET, NAME)?, need(PRESET, 0x143A_8221)?, need(PRESET, 0x8846_6A37)?, need(PRESET, 0xE7DF_F641)?);
        let colour = |r: &[u8], o: usize| four::<3>(r, o).map(|c| c.map(|v| v as f32 / 255.0));
        let presets: HashMap<u32, [[f32; 3]; 2]> = l.records(PRESET).filter(|r| !yes(r, white)).filter_map(|r| Some((u32_at(r, name), [colour(r, first)?, colour(r, second)?]))).collect();
        for (name, four) in sets(PRESETS)? {
            out.colours.insert(name, four.map(|n| presets.get(&n).copied()));
        }
        Ok(out)
    }

    /// What is painted under a part: `set` is what its item calls it, 0 when it doesn't (then it is called like the part, `name`),
    /// `preset` the colour of its hair and `dye` that of its strands.
    pub fn under(&self, set: u32, name: &str, preset: u32, dye: &Dye) -> Vec<Coat> {
        let stem = name.rsplit_once('.').map_or(name, |x| x.0);
        let own = id(&stem.strip_suffix("_full").unwrap_or(stem).to_ascii_lowercase());
        let layers = self.sets.get(&set).or_else(|| self.sets.get(&own));
        let known = self.colours.get(&preset);
        layers.into_iter().flatten().map(|l| (*l, known.and_then(|k| k[l.colour]).unwrap_or_else(|| dye.roots(l.colour)))).collect()
    }
}

impl Layer {
    /// How solid the layer is at a place of its UV set, seen from where `span` of that is one point, and which of its two colours
    /// it has there (0 the first, 1 the second).
    fn at(&self, [hair, way, strokes]: [&Sheet; 3], at: [f32; 2], span: f32) -> (f32, f32) {
        let there = hair.at(at, span)[1];
        let (from, to) = (self.from, if (self.to - self.from).abs() < 1e-4 { self.from + 1e-4 } else { self.to });
        let even = (there - from) / (to - from);
        // the strokes count most where hair begins to be all there, and not at all where there is none or it is full
        let play = (if there <= to { there / to.max(1e-4) } else { (1.0 - there) / (1.0 - to).max(1e-4) }).max(0.0) * self.broken;
        if even + play.abs() <= 0.0 {
            return (0.0, 0.0);
        }
        // the corners of the triangle the place is in, and how near it is to each
        let long = 2.0 * 3f32.sqrt() * self.cells;
        let (x, y) = (at[0] * long - at[1] * long / 3f32.sqrt(), 2.0 * at[1] * long / 3f32.sqrt());
        let (cx, cy, fx, fy) = (x.floor(), y.floor(), x - x.floor(), y - y.floor());
        let corners = if fx + fy < 1.0 { [(0.0, 0.0, 1.0 - fx - fy), (1.0, 0.0, fx), (0.0, 1.0, fy)] } else { [(1.0, 1.0, fx + fy - 1.0), (0.0, 1.0, 1.0 - fx), (1.0, 0.0, 1.0 - fy)] };
        let (mut light, mut solid, mut all) = (0.0, 0.0, 0.0);
        for (i, j, near) in corners {
            let near = near * near;
            if near < 1e-3 {
                continue;
            }
            let (i, j) = (cx + i, cy + j);
            let v = j * 3f32.sqrt() / (2.0 * long);
            let middle = [i / long + v / 3f32.sqrt(), v];
            let lies = way.at(middle, 0.0);
            let (dx, dy) = (2.0 * lies[0] - 1.0, 2.0 * lies[1] - 1.0);
            let far = dx.hypot(dy);
            let (dx, dy) = if far > 1e-5 { (dx / far, dy / far) } else { (1.0, 0.0) };
            let chance = ((12.9898 * i + 78.233 * j).sin() * 43_758.547).rem_euclid(1.0);
            let (ox, oy) = (at[0] - middle[0], at[1] - middle[1]);
            let mut on = [(ox * dy + oy * dx) * self.fine + middle[0] + chance, (oy * dy - ox * dx) * self.fine + middle[1] + chance];
            for k in 0..2 {
                if dx > 0.0 && self.turned[k] {
                    on[k] = 1.0 - on[k];
                }
            }
            let s = strokes.at(on, span * self.fine.abs());
            (light, solid, all) = (light + near * s[0], solid + near * s[2], all + near);
        }
        let (light, solid) = ((light / all.max(1e-6)).powf(2.2), (solid / all.max(1e-6)).powf(2.2));
        ((even + (2.0 * light - 1.0) * play).clamp(0.0, 1.0) * solid * self.strength.clamp(0.0, 1.0), light)
    }
}

type Picture = (usize, usize, Vec<u8>);

fn picture(hash: u64, stores: &mut Stores) -> Option<Picture> {
    let (w, h, px) = stores.pixels(hash).map(|p| (p.0, p.1, p.2)).or_else(|| stores.png(hash).and_then(|p| Image::read(&p).ok()).map(|i| (i.width, i.height, i.rgba())))?;
    (w > 0 && h > 0).then_some((w as usize, h as usize, px))
}

/// The mean colour of a part of a picture: its left and upper edge, how wide and how high it is.
fn mean((w, h, px): &Picture, [x, y, wide, high]: [f32; 4]) -> [f32; 3] {
    let of = |a: f32, n: usize| ((a * n as f32) as usize).min(n - 1);
    let (mut sum, mut n) = ([0u64; 3], 0);
    for y in of(y, *h)..=of(y + high, *h) {
        for x in of(x, *w)..=of(x + wide, *w) {
            (0..3).for_each(|k| sum[k] += px[4 * (y * w + x) + k] as u64);
            n += 1;
        }
    }
    sum.map(|v| (v as f32 / n as f32 / 255.0).max(0.02))
}

/// The colour of a body's skin, as its hands show it, else its feet: as stored, not linear. `app/web/js/model.js` measures alike.
pub fn tone(parts: &[Drawable], stores: &mut Stores) -> Option<[f32; 3]> {
    let hash = ["hand_", "feet_"].iter().find_map(|k| parts.iter().filter(|d| d.name.starts_with(k)).find_map(|d| d.diffuse.iter().flatten().next().copied()))?;
    Some(mean(&picture(hash, stores)?, [0.35, 0.4, 0.3, 0.3]))
}

/// What a face without colour of its own is multiplied by: its forehead becomes `tone`.
fn tint(p: &Picture, tone: [f32; 3]) -> Option<[f32; 3]> {
    let own = mean(p, [0.42, 0.18, 0.16, 0.05]);
    let (least, most) = own.iter().fold((1f32, 0f32), |a, &v| (a.0.min(v), a.1.max(v)));
    (most - least < 0.1 * most).then(|| [0, 1, 2].map(|k| tone[k] / own[k]))
}

/// Paints the layers on the skin `d`: each of its pictures that has faces where a layer is gets one made here instead, kept in
/// `stores` under a number of its own. So does a face that is grey or has none, when the body's `tone` is known.
pub fn paint(d: &mut Drawable, coats: &[Coat], tone: Option<[f32; 3]>, stores: &mut Stores) {
    let mut kept: HashMap<u64, Option<Arc<Sheet>>> = HashMap::new();
    let largest = d.geometries.iter().filter(|g| g.uvs.is_some()).max_by_key(|g| g.indices.len()).map(|g| g.shader);
    for shader in 0..d.diffuse.len() {
        let named = d.diffuse[shader];
        let faces: Vec<&Geometry> = d.geometries.iter().filter(|g| g.shader == shader && !g.indices.is_empty() && g.uvs.is_some()).collect();
        let own: Vec<&Coat> = coats.iter().filter(|c| faces.iter().any(|g| g.sheets[1 + c.0.top as usize].len() == g.positions.len())).collect();
        let tone = tone.filter(|_| largest == Some(shader));
        if own.is_empty() && tone.is_none() {
            continue;
        }
        let mut key = named.unwrap_or(id(&d.name) as u64) ^ 0x524F_4F54;
        for v in tone.iter().flatten() {
            key = (key ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01B3).rotate_left(23);
        }
        for (l, c) in &own {
            let more = [l.from, l.to, l.broken, l.cells, l.fine, l.strength].into_iter().chain(c.iter().flatten().copied()).map(|v| v.to_bits() as u64);
            for v in l.pictures.into_iter().chain(more).chain([l.top as u64]) {
                key = (key ^ v).wrapping_mul(0x0100_0000_01B3).rotate_left(23);
            }
        }
        if !stores.made(key) {
            let (w, h, mut px) = match (named.and_then(|n| picture(n, stores)), tone) {
                (Some(p), tone) => {
                    let by = tone.and_then(|t| tint(&p, t));
                    if own.is_empty() && by.is_none() {
                        continue;
                    }
                    let (w, h, mut px) = smaller(p.0, p.1, p.2);
                    if let Some(by) = by {
                        px.par_chunks_exact_mut(4).for_each(|p| (0..3).for_each(|k| p[k] = (p[k] as f32 * by[k] + 0.5) as u8));
                    }
                    (w, h, px)
                }
                (None, Some(t)) => {
                    let [r, g, b] = t.map(|v| (255.0 * v + 0.5) as u8);
                    (1024, 1024, [r, g, b, 255].repeat(1024 * 1024))
                }
                (None, None) => continue,
            };
            let layers: Vec<(&Coat, [Arc<Sheet>; 3])> = own.iter().filter_map(|c| {
                let [a, b, s] = c.0.pictures.map(|p| kept.entry(p).or_insert_with(|| stores.pixels(p).map(|(w, h, px, _)| Arc::new(Sheet::new(w as usize, h as usize, &px)))).clone());
                Some((*c, [a?, b?, s?]))
            }).collect();
            let sets: Vec<_> = [1, 2].into_par_iter().map(|set| if layers.iter().any(|l| 1 + l.0 .0.top as usize == set) { places(&faces, set, w, h) } else { Vec::new() }).collect();
            px.par_chunks_exact_mut(4).enumerate().for_each(|(i, p)| {
                let (mut sum, mut all) = ([0.0f32; 3], 0.0f32);
                for ((l, colours), [a, b, s]) in &layers {
                    let Some((at, span)) = sets[l.top as usize][i] else { continue };
                    let (much, which) = l.at([a, b, s], at, span);
                    if much > 0.0 {
                        (0..3).for_each(|k| sum[k] += much * (colours[0][k] + (colours[1][k] - colours[0][k]) * which));
                        all += much;
                    }
                }
                if all > 0.0 {
                    let by = all.min(1.0);
                    (0..3).for_each(|k| p[k] = shown(linear(p[k] as f32 / 255.0) * (1.0 - by) + sum[k] / all * by));
                }
            });
            let Ok(png) = quick_png(w as u32, h as u32, &px) else { continue };
            stores.make(key, png);
        }
        d.diffuse[shader] = Some(key);
    }
}

/// A picture half as large as often as it takes to be no larger than `MOST`.
fn smaller(mut w: usize, mut h: usize, mut px: Vec<u8>) -> (usize, usize, Vec<u8>) {
    while w.max(h) > MOST && w > 1 && h > 1 {
        let (nw, nh) = (w / 2, h / 2);
        let mut out = vec![0u8; 4 * nw * nh];
        out.par_chunks_exact_mut(4 * nw).enumerate().for_each(|(y, row)| {
            for x in 0..nw {
                for k in 0..4 {
                    let at = |x: usize, y: usize| px[4 * (y * w + x) + k] as u32;
                    row[4 * x + k] = ((at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1) + 2) / 4) as u8;
                }
            }
        });
        (w, h, px) = (nw, nh, out);
    }
    (w, h, px)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::roots::*;

    fn layer() -> Layer {
        Layer { pictures: [1, 2, 3], from: 0.2, to: 0.8, broken: 1.0, cells: 20.0, fine: 10.0, strength: 1.0, top: false, turned: [false; 2], place: HEAD, colour: 0 }
    }

    fn plain(c: [u8; 4]) -> Sheet {
        Sheet::new(1, 1, &c)
    }

    #[test]
    fn hair_is_where_the_first_picture_says() {
        let (way, strokes) = (plain([255, 128, 0, 255]), plain([186, 0, 255, 255]));
        let much = |green: u8| layer().at([&plain([0, green, 0, 255]), &way, &strokes], [0.4, 0.3], 0.001).0;
        // 186 is a middle one of the strokes' red: it breaks nothing up
        assert_eq!(much(0), 0.0);
        assert!((much(128) - 0.5).abs() < 0.03 && much(255) > 0.98, "{} {}", much(128), much(255));
        // where the strokes are not solid nothing shows
        assert_eq!(layer().at([&plain([0, 255, 0, 255]), &way, &plain([186, 0, 0, 255])], [0.4, 0.3], 0.001).0, 0.0);
    }

    #[test]
    fn strokes_break_up_the_edge_and_not_the_middle() {
        let way = plain([255, 128, 0, 255]);
        let strokes = Sheet::new(2, 1, &[0, 0, 255, 255, 255, 0, 255, 255]);
        let spread = |green: u8| {
            let hair = plain([0, green, 0, 255]);
            let all: Vec<f32> = (0..400).map(|i| layer().at([&hair, &way, &strokes], [0.1 + (i % 20) as f32 * 0.037, 0.1 + (i / 20) as f32 * 0.041], 1e-5).0).collect();
            all.iter().copied().fold(0.0, f32::max) - all.iter().copied().fold(1.0, f32::min)
        };
        assert!(spread(128) > 0.5 && spread(255) < 1e-3, "{} {}", spread(128), spread(255));
    }

    #[test]
    fn colours_left_white_are_those_of_the_strands() {
        let dye = Dye::plain([0.5; 3]);
        let known = [Some([[0.1; 3], [0.2; 3]]), None, None, None];
        let r = Roots { sets: HashMap::from([(id("beardfull_mr1_001"), vec![layer(), Layer { colour: 1, ..layer() }]), (9, vec![layer()])]), colours: HashMap::from([(5, known)]) };
        let c = r.under(0, "beardfull_mr1_001_full.zdd", 5, &dye);
        assert_eq!((c.len(), c[0].1), (2, [[0.1; 3], [0.2; 3]]));
        assert!((c[1].1[0][0] - linear(0.5)).abs() < 1e-6);
        assert_eq!((r.under(9, "beardfull_mr1_001", 0, &dye).len(), r.under(0, "hair_other", 0, &dye).len()), (1, 0));
    }

    #[test]
    fn a_grey_face_gets_the_tone_of_the_hands() {
        let by = tint(&(2, 2, [180, 180, 178, 255].repeat(4)), [0.75, 0.5, 0.4]).unwrap();
        assert!((180.0 / 255.0 * by[0] - 0.75).abs() < 1e-3 && (178.0 / 255.0 * by[2] - 0.4).abs() < 1e-3);
        // a picture of skin stays as it is
        assert_eq!(tint(&(2, 2, [190, 130, 110, 255].repeat(4)), [0.75, 0.5, 0.4]), None);
    }

    #[test]
    fn a_large_picture_gets_smaller() {
        let (w, h, px) = smaller(4096, 2048, vec![7; 4 * 4096 * 2048]);
        assert_eq!((w, h, px.len(), px[5]), (2048, 1024, 4 * 2048 * 1024, 7));
    }
}
