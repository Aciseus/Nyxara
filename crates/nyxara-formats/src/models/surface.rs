//! The surface of weapons and clothes. Their shaders name no picture of their own. The game puts one together while it draws,
//! out of up to eight materials (a cloth, a leather, a steel) and a few maps of the model. This does the same once, for viewers
//! that know pictures only: one picture of colours and one of how rough and how metallic it is.
//!
//! Which material a point has: the first colour of its vertices says it (green, times four). Only where that was left white does
//! the map of areas (`AREAS`, red, times four). Many models name such a map that is not theirs: every cartridge has that of the
//! 9 mm, whose case ends where another's does not. Of 55 garments with both, the two say the same or the vertices are right.
//!
//! Presets: `data.rpf/data/weapon_surface_presets` and `data.rpf/data/pedgarmentpresets_v2`, PSIN files with four hash tables
//! at their root, each `{ u32 chunks, u32 entries, u64 reference }`. A chunk is 16 tags (0x80: free) and 16 entries, an entry
//! starts with its u32 key, then u32 0. The tables are tiles (a pattern that repeats: thread, brushed metal), materials (their
//! tile at +0xC), a kind that is not used here, and presets (the materials of 8 areas from +0x10, tiles of their own for them from
//! +0x30, 0 for the material's). The rest of an entry is lists `{ u32 n, u32 room, u64 reference }`: numbers, colours, flags and
//! textures, a tile's numbers, textures and flags. A value is `{ u32 parameter, 4 bytes, u8 index, u8 area, u16 0 }`, a texture
//! `{ u32 parameter, u32 0, u64 hash, u8 index, u8 area, u16 0, u32 0 }`; 255 is every index or area. A preset's own value wins
//! over its material's, and that over the tile's. The names of the parameters are lower-case words whose joaat they are.
//!
//! How it is put together was found from the game's files and pictures, and with public notes on what the
//! shaders do (the code is our own):
//! - colour: `tiletint`, index 0, made into three stops (a tenth of it, itself, and a paler, lighter one) between which the green
//!   of the tile picks. Indices 2 and 3 are a second set, mixed in by the red of the first map (`WEAR`).
//! - trims (`tintmask...`): up to four masks that repeat, each with its colour, roughness and metal; and a print
//!   (`tintablepattern...`).
//! - folds and edges: the green of the first map, laid over. Clothes are lightened and darkened by its blue; on weapons blue
//!   above the middle is what is engraved, in `engravingcolor`, and blue below it what is painted in, the red marks of a safety
//!   (index 1 of the `engraving...` values).
//! - how rough and how metallic: the tile's red and `tilemetallic`, and the second map (`LAYERS`), its blue on weapons.
//! - what is rubbed off a weapon: the red of the first map, which is bright on edges and scratches. It shows in `abrasioncolor`,
//!   with a metal and a roughness of its own, where one less red is under `abrasionthreshold`, softly by
//!   `abrasionthresholdrange` to both sides, as much as `abrasionmapblendamount` says.
//! - dirt on a weapon: the red of the second map, which is bright in grooves, times `dirtmapblendamount` and how solid
//!   `dirttint` is, in that colour. It is no metal, and as rough as the green of `dirtcontrol`.
//!
//! Weapons have most of these values twice, for a new one (index 0) and a worn one (index 1), and the game mixes the two by how
//! worn a weapon is (`worn`). A new one has a little of both already. Not drawn: seams and the relief of the thread.
//!
//! Which preset a model has: a weapon's is in `weaponinfo` of its weapon, beside the name64 of the model without `_hi` and
//! `_mid` and, in some, textures that take the place of the model's own (record 0x85492DC3): 2,589 of the 2,895 models of
//! weapons.rpf are named there, the others are nearly all the damaged forms (`_d01`) of ammunition that is;
//! a garment's is in the item of `character_kits_streamed` that holds the part (record 0xF795E8BA). A garment comes in many
//! colours: the first item that has a preset is taken.

use nyxara_core::Ctx;
use nyxara_core::error::{Context, Result};
use nyxara_formats::stores::Stores;
use nyxara_formats::wardrobe::Part;
use nyxara_formats::{looks, model, picture, pso, zones};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// `speculartex2`, `materialid` and `speculartex`.
pub const LAYERS: u32 = 0x739E_3D0D;
pub const AREAS: u32 = 0x8ADB_8480;
const WEAR: u32 = 0xC6F4_6E79;
const WEAPON: u32 = 0x8549_2DC3;
const ITEM: u32 = 0xF795_E8BA;
const VARIANT: u32 = 0x37E5_2277;
/// The base colour a kit gives a part that has none: a black picture.
const STAND_IN: u64 = 0x2E67_9672_2388_9F9D;
/// What a model shows whose preset is not known: a light grey.
const PLAIN: [u8; 4] = [176, 176, 176, 255];
/// Shaders of clothes with holes (lace, nets), and of those one sees through.
const CUT: [u32; 4] = [id("ped_standard_muv_cutout"), id("ped_standard_muv_cutout_secmo"), id("ped_standard_lod_muv_cutout"), id("ped_standard_muv_blendshape_cutout")];
const SHEER: [u32; 4] = [id("ped_standard_muv_alpha"), id("ped_standard_muv_alpha_secmo"), id("ped_standard_muv_alpha_blendshape"), id("ped_standard_lod_muv_alpha")];

/// The base colour of a colourway that was asked for (`colourways`): no picture has it, and its preset is painted whatever the
/// garment's own picture.
pub const CHOSEN: u64 = 1;
/// What the kits give most faces: a grey map of the face's areas, which the game mixes with others. It is no picture of skin.
const FACE_MASK: u64 = 0x7fd2_f91e_7284_d663;

/// joaat of a lower-case name.
pub const fn id(name: &str) -> u32 {
    let (b, mut h, mut i) = (name.as_bytes(), 0u32, 0);
    while i < b.len() {
        h = h.wrapping_add(b[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

pub fn linear(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn shown(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// `over` laid over `base`, where `middle` changes nothing.
fn overlay(base: f32, over: f32, middle: f32) -> f32 {
    let m = middle.clamp(1e-3, 0.999);
    if base < m { base * over / m } else { 1.0 - (1.0 - base) * (1.0 - over) / (1.0 - m) }
}

/// One value of a list: its parameter, index and area, and what it is.
type Values<T> = Vec<(u32, u8, u8, T)>;

#[derive(Default)]
struct Values4 {
    numbers: Values<f32>,
    colours: Values<[u8; 4]>,
    flags: Values<u32>,
    maps: Values<u64>,
}

impl Values4 {
    fn read(l: &pso::Layout, e: &[u8], tile: bool) -> Values4 {
        let list = |i: usize, step: usize| -> &[u8] {
            let (Some(n), Some(p)) = (u32_at(e, 16 * i), u64_at(e, 16 * i + 8)) else { return &[] };
            l.resolve(p).filter(|_| n > 0).map_or(&[], |(_, b)| &b[..(n as usize * step).min(b.len())])
        };
        let small = |i: usize| list(i, 12).chunks_exact(12).map(|r| (u32_at(r, 0).unwrap_or(0), r[8], r[9], [r[4], r[5], r[6], r[7]]));
        let maps = list(if tile { 1 } else { 3 }, 24).chunks_exact(24).map(|r| (u32_at(r, 0).unwrap_or(0), r[16], r[17], u64_at(r, 8).unwrap_or(0))).collect();
        Values4 {
            numbers: small(0).map(|v| (v.0, v.1, v.2, f32::from_le_bytes(v.3))).filter(|v| v.3.is_finite()).collect(),
            colours: if tile { Vec::new() } else { small(1).collect() },
            flags: small(2).map(|v| (v.0, v.1, v.2, u32::from_le_bytes(v.3))).collect(),
            maps,
        }
    }
}

/// The presets of one file.
#[derive(Default)]
pub struct Presets {
    tiles: HashMap<u32, Values4>,
    materials: HashMap<u32, (u32, Values4)>,
    /// The materials of eight areas, tiles of their own, and the preset's own values.
    presets: HashMap<u32, ([u32; 8], [u32; 8], Values4)>,
}

impl Presets {
    pub fn read(d: &[u8]) -> Result<Presets> {
        let l = pso::Layout::any(d, 0)?;
        let root = l.root().context("a preset file without a root")?.1;
        // the entries of a table; `lists` is where an entry's lists start
        let table = |i: usize, lists: usize, tile: bool| -> Vec<(&[u8], Values4)> {
            let mut out = Vec::new();
            let (Some(n), Some(b)) = (u32_at(root, 16 * i), u64_at(root, 16 * i + 8).and_then(|p| l.resolve(p))) else { return out };
            let step = if n == 0 { return out } else { b.1.len() / n as usize };
            let size = step.saturating_sub(16) / 16;
            if size < lists + 48 {
                return out;
            }
            for chunk in b.1.chunks_exact(step) {
                for k in (0..16).filter(|&k| chunk[k] != 0x80) {
                    let e = &chunk[16 + k * size..16 + (k + 1) * size];
                    out.push((e, Values4::read(&l, &e[lists..], tile)));
                }
            }
            out
        };
        let key = |e: &[u8]| u32_at(e, 0).unwrap_or(0);
        let eight = |e: &[u8], o: usize| std::array::from_fn(|i| u32_at(e, o + 4 * i).unwrap_or(0));
        Ok(Presets {
            tiles: table(0, 0x10, true).into_iter().map(|(e, v)| (key(e), v)).collect(),
            materials: table(1, 0x10, false).into_iter().map(|(e, v)| (key(e), (u32_at(e, 0xC).unwrap_or(0), v))).collect(),
            presets: table(3, 0x70, false).into_iter().map(|(e, v)| (key(e), (eight(e, 0x10), eight(e, 0x30), v))).collect(),
        })
    }

    pub fn has(&self, preset: u32) -> bool {
        self.presets.contains_key(&preset)
    }

    /// The material of an area of a preset, with its textures; none when no colour is given for it. `worn` is how worn a weapon
    /// is, 0 to 1; clothes have no such thing.
    fn material(&self, preset: u32, area: usize, worn: Option<f32>, sheet: &mut dyn FnMut(u64) -> Option<Arc<Sheet>>) -> Option<Material> {
        let (materials, tiles, own) = self.presets.get(&preset)?;
        let base = self.materials.get(&materials[area]);
        let tile = self.tiles.get(&if tiles[area] != 0 { tiles[area] } else { base?.0 });
        fn pick<T: Copy>(own: &Values<T>, base: Option<&Values<T>>, tile: Option<&Values<T>>, area: usize, name: u32, index: usize) -> Option<T> {
            let is = |v: &&(u32, u8, u8, T)| v.0 == name && (v.1 as usize == index || v.1 == 255);
            let own_at = |a: u8| own.iter().find(|v| is(v) && v.2 == a);
            own_at(area as u8).or_else(|| own_at(255)).or_else(|| base?.iter().find(is)).or_else(|| tile?.iter().find(is)).map(|v| v.3)
        }
        let number = |name: &str, index: usize| pick(&own.numbers, base.map(|b| &b.1.numbers), tile.map(|t| &t.numbers), area, id(name), index);
        let colour = |name: &str, index: usize| pick(&own.colours, base.map(|b| &b.1.colours), None, area, id(name), index).filter(|c| *c != [0; 4]);
        let flag = |name: &str, index: usize| pick(&own.flags, base.map(|b| &b.1.flags), tile.map(|t| &t.flags), area, id(name), index);
        let map = |name: &str, index: usize| pick(&own.maps, base.map(|b| &b.1.maps), tile.map(|t| &t.maps), area, id(name), index).filter(|&h| h != 0);
        // where a pattern that repeats lies: `{word}scale`, `{word}rotation`, `{word}translation`
        let place = |word: &str, i: usize| {
            let n = |end: &str, i: usize| number(&format!("{word}{end}"), i);
            let u = n("scale", 2 * i).unwrap_or(1.0);
            Place { scale: [u, n("scale", 2 * i + 1).unwrap_or(u)], turn: n("rotation", i).unwrap_or(0.0).sin_cos(), shift: [n("translation", 2 * i).unwrap_or(0.0), n("translation", 2 * i + 1).unwrap_or(0.0)] }
        };
        // the values that are there for a new weapon and for a worn one
        let old = worn.unwrap_or(0.0).clamp(0.0, 1.0);
        let aged = |name: &str, none: f32| { let (a, b) = (number(name, 0).unwrap_or(none), number(name, 1).unwrap_or(none)); if old > 0.0 { a + (b - a) * old } else { a } };
        let aged_colour = |name: &str| {
            let a = colour(name, 0).or_else(|| colour(name, 1).filter(|_| old > 0.0))?;
            let b = colour(name, 1).filter(|_| old > 0.0).unwrap_or(a);
            Some([0, 1, 2, 3].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * old).round() as u8))
        };
        let first = colour("tiletint", 0).and(aged_colour("tiletint"))?;
        let engraving = |i: usize| colour("engravingcolor", i).map(|c| Engraving {
            colour: [0, 1, 2].map(|k| linear(c[k] as f32 / 255.0)),
            strength: number("engravingblendamount", i).unwrap_or(0.0) * c[3] as f32 / 255.0,
            rough: number("engravingroughness", i).unwrap_or(0.0),
            metal: number("engravingmetallic", i).unwrap_or(0.0),
        });
        let rubbed = worn.and(colour("abrasioncolor", 0)).map(|c| Rubbed {
            colour: [0, 1, 2].map(|k| linear(c[k] as f32 / 255.0)),
            strength: aged("abrasionmapblendamount", 0.0) * c[3] as f32 / 255.0,
            under: aged("abrasionthreshold", 0.0),
            soft: aged("abrasionthresholdrange", 0.1),
            rough: (number("abrasionroughness", 0).unwrap_or(0.0), number("abrasionroughnessvariationblendamount", 0).unwrap_or(0.0)),
            metal: number("abrasionmetallic", 0).unwrap_or(0.0),
        }).filter(|r| r.strength > 0.0);
        let dirt = worn.and(aged_colour("dirttint")).map(|c| Dirt {
            tint: Stops::of(c),
            strength: aged("dirtmapblendamount", 0.0) * c[3] as f32 / 255.0,
            rough: colour("dirtcontrol", 0).map_or(1.0, |c| c[1] as f32 / 255.0),
        }).filter(|d| d.strength > 0.0);
        let trims = (0..4).filter_map(|i| {
            let strength = number("tintmaskopacity", i).unwrap_or(1.0);
            let tint = |i| colour("tintmasktint", i).map(|c| (Stops::of(c), strength * c[3] as f32 / 255.0));
            Some(Trim {
                map: map("tintmaskmap", i).and_then(&mut *sheet)?,
                place: place("tintmask", i),
                turned: flag("tintmaskflags", i).unwrap_or(0) & 4 != 0,
                tints: [tint(i), tint(4 + i)],
                rough: (number("tintmaskroughness", i).unwrap_or(0.0), number("tintmaskroughnessopacity", i).unwrap_or(0.0)),
                metal: (number("tintmaskmetallic", i).unwrap_or(0.0), number("tintmaskmetallicopacity", i).unwrap_or(0.0)),
            })
        }).collect();
        let print = map("tintablepatternmap", 0).and_then(&mut *sheet).map(|map| Print {
            map,
            place: place("tintablepattern", 0),
            strength: number("tintablepatternopacity", 0).unwrap_or(1.0),
            tints: std::array::from_fn(|i| colour("tintablepatterntint", i).filter(|c| c[3] > 0).map(|c| (Stops::of(c), c[3] as f32 / 255.0))),
        });
        let flags = flag("tileflags", 0).unwrap_or(0) | flag("tilepresetflags", 0).unwrap_or(0);
        Some(Material {
            tints: [Some((Stops::of(first), first[3] as f32 / 255.0)), colour("tiletint", 2).map(|c| (Stops::of(c), c[3] as f32 / 255.0))],
            second: number("albedovariationblendamount", 0).unwrap_or(0.0),
            tile: map("tilematerialmap", 0).and_then(&mut *sheet),
            place: Place { shift: [0.0; 2], ..place("tile", 0) }.even(),
            metal: number("tilemetallic", 0).unwrap_or(0.0),
            metal_in_tile: flags & 0x1_0000 != 0,
            rough: pick(&own.numbers, base.map(|b| &b.1.numbers), tile.map(|t| &t.numbers), area, 0xBA09_F178, 0).unwrap_or(1.0),
            folds: (aged("curvatureblendamount", 0.0), number("curvaturemultiplier", 0).unwrap_or(1.0), number("curvatureblendmidtone", 0).unwrap_or(0.5)),
            light: (number("abrasionmapblendamount", 0).unwrap_or(0.0), number("abrasionmapblendmidtone", 0).unwrap_or(0.5)),
            rough_map: (aged("roughnessmapblendamount", 1.0), number("roughnessmapblendmidtone", 0).unwrap_or(0.5)),
            engraved: [engraving(0), engraving(1)],
            rubbed,
            dirt,
            trims,
            print,
        })
    }
}

/// A picture that repeats, and its smaller sizes.
pub struct Sheet(Vec<(usize, usize, Vec<[u8; 4]>)>);

impl Sheet {
    pub fn new(wide: usize, high: usize, px: &[u8]) -> Sheet {
        let mut sizes = vec![(wide.max(1), high.max(1), px.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect::<Vec<_>>())];
        while let Some((w, h, p)) = sizes.last().filter(|s| s.0 > 1 || s.1 > 1) {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let next = (0..nw * nh).map(|i| {
                let (x, y) = (2 * (i % nw), 2 * (i / nw));
                let four = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(x, y)| p[y.min(h - 1) * w + x.min(w - 1)]);
                std::array::from_fn(|c| (four.iter().map(|q| q[c] as u32).sum::<u32>().div_ceil(4)).min(255) as u8)
            }).collect();
            sizes.push((nw, nh, next));
        }
        Sheet(sizes)
    }

    /// What it shows at a place, seen from where `span` of it is one point; 0 to 1.
    pub fn at(&self, at: [f32; 2], span: f32) -> [f32; 4] {
        let level = (span * self.0[0].0.max(self.0[0].1) as f32).max(1.0).log2().round() as usize;
        let (w, h, p) = &self.0[level.min(self.0.len() - 1)];
        let (x, y) = (at[0] * *w as f32 - 0.5, at[1] * *h as f32 - 0.5);
        if !x.is_finite() || !y.is_finite() {
            return [0.5; 4];
        }
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let (x0, y0) = ((x.floor() as i64).rem_euclid(*w as i64) as usize, (y.floor() as i64).rem_euclid(*h as i64) as usize);
        let (x1, y1) = ((x0 + 1) % w, (y0 + 1) % h);
        let (a, b, c, d) = (p[y0 * w + x0], p[y0 * w + x1], p[y1 * w + x0], p[y1 * w + x1]);
        std::array::from_fn(|k| ((a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx) * (1.0 - fy) + (c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx) * fy) / 255.0)
    }
}

/// How a pattern that repeats lies on the second UV set of a model.
struct Place {
    scale: [f32; 2],
    turn: (f32, f32),
    shift: [f32; 2],
}

impl Place {
    /// A tile has one scale, not two.
    fn even(self) -> Place {
        Place { scale: [self.scale[0]; 2], ..self }
    }

    fn see(&self, map: &Sheet, at: [f32; 2], span: f32) -> [f32; 4] {
        let ([u, v], (sin, cos)) = ([at[0] * self.scale[0], at[1] * self.scale[1]], self.turn);
        map.at([u * cos - v * sin + self.shift[0], u * sin + v * cos + self.shift[1]], span * self.scale[0].abs().max(self.scale[1].abs()))
    }
}

/// The three colours a tint is made into, linear.
#[derive(Clone, Copy)]
struct Stops([[f32; 3]; 3]);

impl Stops {
    fn of(c: [u8; 4]) -> Stops {
        let c = [0, 1, 2].map(|k| linear(c[k] as f32 / 255.0));
        let most = c[0].max(c[1]).max(c[2]);
        let light = c.map(|v| (0.45 + 0.55 * most) * if most > 0.0 { 0.45 + 0.55 * v / most } else { 1.0 });
        Stops([c.map(|v| 0.1 * v), c, light])
    }

    fn at(&self, grey: f32) -> [f32; 3] {
        let t = 2.0 * grey.clamp(0.0, 1.0);
        if t < 1.0 { mix(self.0[0], self.0[1], t) } else { mix(self.0[1], self.0[2], t - 1.0) }
    }
}

struct Trim {
    map: Arc<Sheet>,
    place: Place,
    /// Its mask counts the other way round.
    turned: bool,
    tints: [Option<(Stops, f32)>; 2],
    rough: (f32, f32),
    metal: (f32, f32),
}

struct Print {
    map: Arc<Sheet>,
    place: Place,
    strength: f32,
    /// Three for the first set of colours and three for the second.
    tints: [Option<(Stops, f32)>; 6],
}

struct Engraving {
    colour: [f32; 3],
    strength: f32,
    rough: f32,
    metal: f32,
}

/// What shows where a weapon is rubbed: how much at most, where it starts and how softly.
struct Rubbed {
    colour: [f32; 3],
    strength: f32,
    under: f32,
    soft: f32,
    /// How rough, and how much the tile's own roughness changes that.
    rough: (f32, f32),
    metal: f32,
}

impl Rubbed {
    /// How much of it shows where the model's map says `edge`.
    fn at(&self, edge: f32) -> f32 {
        let (left, soft) = (1.0 - edge, self.soft.abs());
        let kept = if soft < 1e-3 { (left >= self.under) as u8 as f32 } else {
            let t = ((left - self.under + soft) / (2.0 * soft)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        (self.strength * (1.0 - kept)).clamp(0.0, 1.0)
    }
}

struct Dirt {
    tint: Stops,
    strength: f32,
    rough: f32,
}

struct Material {
    tints: [Option<(Stops, f32)>; 2],
    second: f32,
    tile: Option<Arc<Sheet>>,
    place: Place,
    metal: f32,
    metal_in_tile: bool,
    rough: f32,
    /// How much, how steep, and what changes nothing.
    folds: (f32, f32, f32),
    light: (f32, f32),
    rough_map: (f32, f32),
    /// What is cut into a weapon, and what is painted on it.
    engraved: [Option<Engraving>; 2],
    rubbed: Option<Rubbed>,
    dirt: Option<Dirt>,
    trims: Vec<Trim>,
    print: Option<Print>,
}

/// What a point looks like: its colour (linear), how much of it there is, how rough it is and how metallic.
struct Look {
    colour: [f32; 3],
    cover: f32,
    rough: f32,
    metal: f32,
}

impl Material {
    fn plain() -> Material {
        let one = || Place { scale: [1.0; 2], turn: (0.0, 1.0), shift: [0.0; 2] };
        Material {
            tints: [Some((Stops::of(PLAIN), 1.0)), None], second: 0.0, tile: None, place: one(), metal: 0.0, metal_in_tile: false, rough: 1.0,
            folds: (0.3, 1.0, 0.5), light: (0.0, 0.5), rough_map: (1.0, 0.5), engraved: [None, None], rubbed: None, dirt: None, trims: Vec::new(), print: None,
        }
    }

    /// The point `at` of the second UV set, `span` wide. `wear` and `layers` are what the model's two maps show there.
    fn look(&self, at: [f32; 2], span: f32, wear: [f32; 4], layers: [f32; 4], weapon: bool) -> Look {
        let tile = self.tile.as_ref().map_or([0.5, 0.5, self.metal, 1.0], |t| self.place.see(t, at, span));
        let grey = tile[1];
        let masks: Vec<f32> = self.trims.iter().map(|t| { let m = t.place.see(&t.map, at, span)[0]; if t.turned { 1.0 - m } else { m } }).collect();
        let set = |i: usize| -> Option<[f32; 3]> {
            let (stops, much) = self.tints[i].as_ref()?;
            let mut c = mix([grey; 3], stops.at(grey), *much);
            if let Some(p) = &self.print {
                let s = p.place.see(&p.map, at, span);
                let tints = if i == 1 && p.tints[3].is_some() { &p.tints[3..] } else { &p.tints[..3] };
                let printed = match &tints[0] {
                    Some((first, much)) => {
                        let g = overlay(grey, s[1], 0.5);
                        let mut c = mix([s[0], s[1], s[2]], first.at(g), *much);
                        for (tint, by) in [(&tints[1], s[0]), (&tints[2], s[2])] {
                            if let Some((t, much)) = tint {
                                c = mix(c, t.at(g), (much * by).clamp(0.0, 1.0));
                            }
                        }
                        c
                    }
                    None => [0, 1, 2].map(|k| overlay(grey, s[k], 0.5)),
                };
                c = mix(c, printed, (p.strength * s[3]).clamp(0.0, 1.0));
            }
            for (t, m) in self.trims.iter().zip(&masks) {
                if let Some((stops, much)) = &t.tints[i] {
                    c = mix(c, stops.at(grey), (m * much).clamp(0.0, 1.0));
                }
            }
            Some(c)
        };
        let mut c = set(0).unwrap_or([0.5; 3]);
        let by = (self.second * wear[0]).clamp(0.0, 1.0);
        if let Some(b) = if by > 0.0 { set(1) } else { None } {
            c = mix(c, b, by);
        }
        if self.folds.0 != 0.0 {
            let (much, steep, middle) = self.folds;
            let g = wear[1].clamp(0.0, 1.0);
            let bend = |t: f32| 0.5 * (2.0 * t).powf(steep.max(0.0));
            let g = linear(if g < 0.5 { bend(g) } else { 1.0 - bend(1.0 - g) });
            c = c.map(|v| v + (overlay(v, g, linear(middle)) - v) * much);
        }
        let (mut rough, mut metal) = ((tile[0] * self.rough).clamp(0.0, 1.0), if self.metal_in_tile { tile[2] } else { self.metal });
        rough += (overlay(rough, if weapon { layers[2] } else { layers[1] }, self.rough_map.1) - rough) * self.rough_map.0;
        for (t, m) in self.trims.iter().zip(&masks) {
            rough += (t.rough.0 - rough) * (m * t.rough.1).clamp(0.0, 1.0);
            metal += (t.metal.0 - metal) * (m * t.metal.1).clamp(0.0, 1.0);
        }
        if weapon {
            if let Some(r) = &self.rubbed {
                let by = r.at(wear[0]);
                let own = r.rough.0 + (overlay(r.rough.0, tile[0], 0.5) - r.rough.0) * r.rough.1;
                (c, rough, metal) = (mix(c, r.colour, by), rough + (own - rough) * by, metal + (r.metal - metal) * by);
            }
            let side = 2.0 * wear[2] - 1.0;
            for (e, side) in self.engraved.iter().zip([side, -side]) {
                if let Some(e) = e {
                    let by = (side - 0.02).clamp(0.0, 1.0) * e.strength.clamp(0.0, 1.0);
                    (c, rough, metal) = (mix(c, e.colour, by), rough + (e.rough - rough) * by, metal + (e.metal - metal) * by);
                }
            }
            if let Some(d) = &self.dirt {
                let by = (layers[0] * d.strength).clamp(0.0, 1.0);
                (c, rough, metal) = (mix(c, d.tint.at(grey), by), rough + (d.rough - rough) * by, metal * (1.0 - by));
            }
        } else if self.light.0 != 0.0 {
            c = c.map(|v| v + ((v + 2.0 * (wear[2] - self.light.1)).clamp(0.0, 1.0) - v) * self.light.0);
        }
        Look { colour: c, cover: tile[3], rough: rough.clamp(0.0, 1.0), metal: metal.clamp(0.0, 1.0) }
    }
}

/// The presets of the weapons and clothes of a game folder, and which model has which.
#[derive(Default)]
pub struct Surfaces {
    weapons: Option<Presets>,
    clothes: Option<Presets>,
    /// A weapon model's texture -> its preset.
    by_texture: HashMap<u64, u32>,
    /// The name64 of a weapon model or a garment's part -> its preset, a garment's that of the first item that has one.
    /// A garment's part can come in several colours: one preset for each item of the kits that has it, in their order.
    by_part: HashMap<u64, Vec<u32>>,
    /// The name64 of a weapon model -> the textures its weapon gives it instead of its own, by parameter.
    given: HashMap<u64, Vec<(u32, u64)>>,
    /// Patterns that repeat, as they were asked for.
    sheets: HashMap<u64, Option<Arc<Sheet>>>,
}

impl Surfaces {
    /// Only what `name` needs is read: a weapon's presets for a weapon, the clothes' for anything else.
    pub fn open(ctx: &Ctx, game: &Path, weapon: bool) -> Surfaces {
        let mt = ctx.exe.platform.ext("mt");
        let file = |at: &str| -> Result<Vec<u8>> {
            let (a, e) = ctx.open(&game.join(format!("{at}{mt}")).to_string_lossy())?;
            a.read(&ctx.exe, &e.context("it is an archive")?)
        };
        let said = |what: &str, e: nyxara_core::error::Error| eprintln!("{what}: {e:#}: models come out in grey");
        let mut out = Surfaces::default();
        if weapon {
            out.weapons = file("data.rpf/data/weapon_surface_presets").and_then(|d| Presets::read(&d)).map_err(|e| said("weapon colours", e)).ok();
            match ctx.open(&game.join("packs.rpf/packs/base/data/weapons/weapon_metadata.rpf").to_string_lossy()) {
                Ok((a, _)) => {
                    for e in a.entries.iter().filter(|e| !a.is_archive(e)) {
                        if let Ok(d) = a.read(&ctx.exe, e) {
                            let _ = out.weapon_file(&d, e.first as usize);
                        }
                    }
                }
                Err(e) => said("weapons", e),
            }
        } else {
            out.clothes = file("data.rpf/data/pedgarmentpresets_v2").and_then(|d| Presets::read(&d)).map_err(|e| said("clothes' colours", e)).ok();
            if let Err(e) = file("packs.rpf/packs/base/data/character_kits_streamed").and_then(|d| out.kits(&d)) {
                said("clothes", e);
            }
        }
        out
    }

    fn weapon_file(&mut self, d: &[u8], virt: usize) -> Result<()> {
        let l = pso::Layout::any(d, virt)?;
        let Some(preset) = l.place(WEAPON, 0x72F5_E33E) else { return Ok(()) };
        let model = l.place(WEAPON, 0xE7CB_9E1B);
        let maps: Vec<(u32, usize)> = [(WEAR, 0x4832_6F42), (LAYERS, 0x6AEC_B4B6), (AREAS, 0x9A54_27E8), (0, 0xD689_B17F)].into_iter().filter_map(|n| Some((n.0, l.place(WEAPON, n.1)?))).collect();
        for r in l.records(WEAPON) {
            let Some(p) = u32_at(r, preset).filter(|&p| p != 0) else { continue };
            let given: Vec<(u32, u64)> = maps.iter().filter_map(|&(k, o)| Some((k, u64_at(r, o).filter(|&t| t != 0)?))).collect();
            if let Some(name) = model.and_then(|o| u64_at(r, o)).filter(|&n| n != 0) {
                if !self.by_part.contains_key(&name) {
                    self.by_part.insert(name, vec![p]);
                    self.given.insert(name, given.clone());
                }
            }
            for (_, t) in given {
                self.by_texture.entry(t).or_insert(p);
            }
        }
        Ok(())
    }

    fn kits(&mut self, d: &[u8]) -> Result<()> {
        let l = pso::Layout::any(d, 0)?;
        let need = |c, n| l.place(c, n).context("a kit file of another form");
        let (preset, variants, part) = (need(ITEM, 0xE13E_BAF8)?, need(ITEM, 0xEBAC_F18C)?, need(VARIANT, 0xE7CB_9E1B)?);
        let stride = l.size(VARIANT).context("a kit file of another form")?;
        for r in l.records(ITEM) {
            let Some(p) = u32_at(r, preset).filter(|&p| p != 0 && self.clothes.as_ref().is_some_and(|c| c.has(p))) else { continue };
            for v in l.list(r, variants, stride).chunks_exact(stride) {
                if let Some(name) = u64_at(v, part).filter(|&n| n != 0) {
                    let all = self.by_part.entry(name).or_default();
                    if !all.contains(&p) {
                        all.push(p);
                    }
                }
            }
        }
        Ok(())
    }

    /// The preset of a model's shader, by the part it is or the textures it names, and the name64 it was found under.
    fn preset(&self, maps: &[(u32, u64)], name: &str) -> Option<(u32, u64)> {
        let of = |n: &str| { let h = nyxara_core::hash::name64(n); self.by_part.get(&h).and_then(|all| all.first()).map(|&p| (p, h)) };
        let stem = model::part_stem(name);
        if self.clothes.is_some() {
            return of(stem);
        }
        let level = stem.strip_suffix("_hi").or_else(|| stem.strip_suffix("_mid")).unwrap_or(stem);
        let whole = level.rsplit_once("_d").filter(|x| !x.1.is_empty() && x.1.bytes().all(|b| b.is_ascii_digit())).map_or(level, |x| x.0);
        of(level).or_else(|| of(whole)).or_else(|| maps.iter().find_map(|m| self.by_texture.get(&m.1)).map(|&p| (p, 0)))
    }

    /// The presets a garment comes in, the one it is shown with first.
    pub fn colourways(&self, name: &str) -> Vec<u32> {
        self.by_part.get(&nyxara_core::hash::name64(model::part_stem(name))).cloned().unwrap_or_default()
    }

    /// Gives every shader of `ds` that has layers and no picture two made here, kept in `stores` under numbers of their own.
    pub fn dress(&mut self, ds: &mut [model::Drawable], data: &[u8], virt: usize, name: &str, own: Option<Part>, stores: &mut Stores) -> Result<()> {
        let kinds = model::shader_names(data, virt).unwrap_or_default();
        for (di, (d, shaders)) in ds.iter_mut().zip(model::shader_textures(data, virt)?).enumerate() {
            for (si, maps) in shaders.iter().enumerate().take(d.diffuse.len()) {
                let has = |p: u32| maps.iter().any(|m| m.0 == p);
                // a colourway that was asked for is painted also over the garment's own picture
                let chosen = own.is_some_and(|p| p.colour == CHOSEN && p.preset != 0);
                if !(has(LAYERS) || has(AREAS)) || !chosen && d.diffuse[si].is_some_and(|h| stores.holds(h)) {
                    continue;
                }
                let weapon = self.weapons.is_some();
                let old = weapon.then(|| WORN.with(|w| w.get()));
                let known = own.filter(|p| p.preset != 0 && self.clothes.as_ref().is_some_and(|c| c.has(p.preset))).map(|p| (p.preset, 0)).or_else(|| self.preset(maps, name));
                let given = known.and_then(|k| self.given.get(&k.1));
                let of = |p: u32| given.and_then(|g| g.iter().find(|m| m.0 == p)).or_else(|| maps.iter().find(|m| m.0 == p)).map(|m| m.1);
                let (wear, layers, areas) = (of(WEAR), of(LAYERS), of(AREAS));
                let mut key = nyxara_core::hash::name64(name) ^ ((di as u64) << 8 | si as u64);
                for v in [known.map_or(0, |k| k.0) as u64, wear.unwrap_or(1), layers.unwrap_or(2), areas.unwrap_or(3), data.len() as u64, old.map_or(0, |w| w.to_bits() as u64)] {
                    key = (key ^ v).wrapping_mul(0x0100_0000_01B3).rotate_left(23);
                }
                let kind = kinds.get(di).and_then(|k| k.get(si)).copied().unwrap_or(0);
                let clear = if CUT.contains(&kind) { 1 } else if SHEER.contains(&kind) { 2 } else { 0 };
                let slots = if stores.viewing { apart(d, si) } else { vec![si] };
                let keys: Vec<u64> = (0..slots.len() as u64).map(|i| key.rotate_left(i as u32) ^ i).collect();
                if !keys.iter().all(|&k| stores.made(k)) {
                    let read = |h: Option<u64>| stores.pixels(h?).map(|(w, h, px, _)| Sheet::new(w as usize, h as usize, &px));
                    let maps = Maps { wear: read(wear), layers: read(layers), areas: read(areas) };
                    let presets = self.weapons.as_ref().or(self.clothes.as_ref());
                    let sheets = &mut self.sheets;
                    if sheets.len() > 60 {
                        sheets.clear();
                    }
                    let mut sheet = |h: u64| sheets.entry(h).or_insert_with(|| stores.pixels(h).map(|(w, h, mut px, srgb)| {
                        if srgb {
                            px.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|k| p[k] = (linear(p[k] as f32 / 255.0) * 255.0).round() as u8));
                        }
                        Arc::new(Sheet::new(w as usize, h as usize, &px))
                    })).clone();
                    let mut eight: Vec<Option<Material>> = (0..8).map(|a| presets?.material(known?.0, a, old, &mut sheet)).collect();
                    let first = eight.iter().position(Option::is_some);
                    let spare = first.and_then(|f| presets?.material(known?.0, f, old, &mut sheet)).unwrap_or_else(Material::plain);
                    eight.push(Some(spare));
                    for (&slot, &key) in slots.iter().zip(&keys) {
                        let faces: Vec<&model::Geometry> = d.geometries.iter().filter(|g| g.shader == slot && g.uvs.is_some()).collect();
                        let (colours, rest) = paint(&faces, &maps, &eight, weapon, clear, if weapon { 2048 } else { 1024 })?;
                        stores.make(key, colours);
                        stores.make(!key, rest);
                    }
                }
                d.shine.resize(d.diffuse.len(), None);
                d.clear.resize(d.diffuse.len(), 0);
                for (&slot, &key) in slots.iter().zip(&keys) {
                    (d.diffuse[slot], d.shine[slot], d.clear[slot]) = (Some(key), Some(!key), clear);
                }
            }
        }
        Ok(())
    }
}

/// How worn weapons are where `worn` says nothing: the bits of a number from 0 to 1.
static USUAL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static WORN: std::cell::Cell<f32> = std::cell::Cell::new(f32::from_bits(USUAL.load(std::sync::atomic::Ordering::Relaxed)));
}

/// Has every weapon of this run as worn as `how`, from 0 to 1. To be said before anything is painted.
pub fn usually_worn(how: f32) {
    USUAL.store(how.clamp(0.0, 1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Does `f` with every weapon it paints as worn as `how`: 0 is new, 1 as worn as they get.
pub fn worn<T>(how: f32, f: impl FnOnce() -> T) -> T {
    /// Puts back what was there, also when `f` fails.
    struct Back(f32);
    impl Drop for Back {
        fn drop(&mut self) {
            WORN.with(|w| w.set(self.0));
        }
    }
    let _back = Back(WORN.with(|w| w.replace(if how.is_finite() { how.clamp(0.0, 1.0) } else { 0.0 })));
    f()
}

/// Whether a model of this name takes its colours from the weapons' presets.
pub fn is_weapon(name: &str) -> bool {
    model::part_stem(name).to_ascii_lowercase().starts_with("w_")
}

/// The maps of a model.
struct Maps {
    wear: Option<Sheet>,
    layers: Option<Sheet>,
    areas: Option<Sheet>,
}

/// A point of the picture that a face covers: where it is on the second UV set, how much of that it spans, and the material its
/// vertices name.
#[derive(Clone, Copy)]
struct Spot {
    at: [f32; 2],
    span: f32,
    area: u8,
}

/// The vertices name no material: the map of areas says it.
const ASK: u8 = 8;
const NONE: Spot = Spot { at: [0.0; 2], span: 0.0, area: 255 };

/// The material most vertices of a face name; `ASK` for none.
fn named(g: &model::Geometry, t: [usize; 3]) -> u8 {
    let n = t.map(|i| g.marks.get(i).map_or(ASK, |m| (m[1] >> 2).min(ASK)));
    if n[1] == n[2] { n[1] } else { n[0] }
}

/// Faces of two materials may lie on the same place of the picture (the inside of a receiver on its outside). Then one picture
/// can't show both: the faces of the second get a shader of their own. Says which shaders are to be painted instead of `si`.
fn apart(d: &mut model::Drawable, si: usize) -> Vec<usize> {
    const SIDE: usize = 256;
    let (mut seen, mut much, mut both) = (vec![0u16; SIDE * SIDE], [0u32; 9], [[0u32; 9]; 9]);
    for g in d.geometries.iter().filter(|g| g.shader == si) {
        cover(g, SIDE, SIDE, &mut |i, _, _, area| {
            for b in (0..9).filter(|&b| b != area as usize && seen[i] & 1 << b != 0) {
                both[area as usize][b] += 1;
                both[b][area as usize] += 1;
            }
            if seen[i] & 1 << area == 0 {
                much[area as usize] += 1;
            }
            seen[i] |= 1 << area;
        });
    }
    let mut order: Vec<usize> = (0..9).filter(|&a| much[a] > 0).collect();
    order.sort_by_key(|&a| std::cmp::Reverse(much[a]));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for a in order {
        match groups.iter_mut().find(|g| g.iter().all(|&b| both[a][b] * 25 <= much[a].min(much[b]))) {
            Some(g) => g.push(a),
            None => groups.push(vec![a]),
        }
    }
    let mut slots = vec![si];
    for group in groups.iter().skip(1) {
        let slot = d.diffuse.len();
        let mut more = Vec::new();
        for g in d.geometries.iter_mut().filter(|g| g.shader == si) {
            let (mut own, mut other) = (Vec::new(), Vec::new());
            for t in g.indices.chunks_exact(3) {
                let area = named(g, [t[0] as usize, t[1] as usize, t[2] as usize]) as usize;
                if group.contains(&area) { other.extend_from_slice(t) } else { own.extend_from_slice(t) }
            }
            if !other.is_empty() {
                let mut cut = model::Geometry { indices: Vec::new(), ..g.clone() };
                (cut.indices, cut.shader, g.indices) = (other, slot, own);
                more.push(cut);
            }
        }
        d.geometries.extend(more);
        d.geometries.retain(|g| g.positions.is_empty() || !g.indices.is_empty());
        d.diffuse.push(d.diffuse[si]);
        if let Some(&b) = d.bump.get(si) {
            d.bump.resize(slot, None);
            d.bump.push(b);
        }
        slots.push(slot);
    }
    slots
}

/// Calls `on` for each point of a picture of `w` by `h` that a face of `g` covers: the point, where that is on the second UV set,
/// how much of it the point spans, and the face's material.
fn cover(g: &model::Geometry, w: usize, h: usize, on: &mut dyn FnMut(usize, [f32; 2], f32, u8)) {
    let Some(uvs) = &g.uvs else { return };
    cover_on(g, if g.sheets[0].len() == uvs.len() { &g.sheets[0] } else { uvs }, w, h, on);
}

/// `cover` with where the vertices are on any other set, `tiles`.
fn cover_on(g: &model::Geometry, tiles: &[[f32; 2]], w: usize, h: usize, on: &mut dyn FnMut(usize, [f32; 2], f32, u8)) {
    let Some(uvs) = g.uvs.as_ref().filter(|u| u.len() == tiles.len()) else { return };
    for t in g.indices.chunks_exact(3) {
        let t = [t[0] as usize, t[1] as usize, t[2] as usize];
        if t.iter().any(|&i| i >= uvs.len()) {
            continue;
        }
        let p = t.map(|i| [uvs[i][0] * w as f32, uvs[i][1] * h as f32]);
        let q = t.map(|i| tiles[i]);
        let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let all = turn(p[0], p[1], p[2]);
        let (lo, hi) = ([0, 1].map(|k| p.iter().map(|v| v[k]).fold(f32::MAX, f32::min).floor()), [0, 1].map(|k| p.iter().map(|v| v[k]).fold(f32::MIN, f32::max).ceil()));
        if !all.is_finite() || all.abs() < 1e-6 || hi[0] - lo[0] > 4.0 * w as f32 || hi[1] - lo[1] > 4.0 * h as f32 || lo.iter().chain(&hi).any(|v| v.abs() > 1e7) {
            continue;
        }
        let (area, span) = (named(g, t), (turn(q[0], q[1], q[2]) / all).abs().sqrt());
        for y in lo[1] as i64..=hi[1] as i64 {
            for x in lo[0] as i64..=hi[0] as i64 {
                let c = [x as f32 + 0.5, y as f32 + 0.5];
                let b = [turn(c, p[1], p[2]) / all, turn(p[0], c, p[2]) / all, turn(p[0], p[1], c) / all];
                if b.iter().all(|&v| v >= -1e-4) {
                    let at = [0, 1].map(|k| b[0] * q[0][k] + b[1] * q[1][k] + b[2] * q[2][k]);
                    on(y.rem_euclid(h as i64) as usize * w + x.rem_euclid(w as i64) as usize, at, span, area);
                }
            }
        }
    }
}

/// The faces laid out in a picture of `w` by `h`.
fn lay_out(faces: &[&model::Geometry], w: usize, h: usize) -> Vec<Spot> {
    let mut out = vec![NONE; w * h];
    for g in faces {
        cover(g, w, h, &mut |i, at, span, area| out[i] = Spot { at, span, area });
    }
    widen(&mut out, w, h);
    out
}

/// Where each point of a picture of `w` by `h` is on the UV set 2 or 3 of a skin (`sheets[set]`), and how much of it the point
/// spans; none where no face is. Faces that leave the set's own square have no place on it.
pub fn places(faces: &[&model::Geometry], set: usize, w: usize, h: usize) -> Vec<Option<([f32; 2], f32)>> {
    let mut out = vec![NONE; w * h];
    let mut away = vec![false; w * h];
    for g in faces {
        let on = &g.sheets[set];
        let inside = |i: u32| on.get(i as usize).is_some_and(|p| p.iter().all(|v| (-1e-3..=1.001).contains(v)));
        let (mut own, mut rest) = (model::Geometry { indices: Vec::new(), ..(*g).clone() }, Vec::new());
        for t in g.indices.chunks_exact(3) {
            if t.iter().all(|&i| inside(i)) { own.indices.extend_from_slice(t) } else { rest.extend_from_slice(t) }
        }
        cover_on(&own, on, w, h, &mut |i, at, span, _| out[i] = Spot { at, span, area: 0 });
        own.indices = rest;
        cover_on(&own, on, w, h, &mut |i, _, _, _| away[i] = true);
    }
    // a face without a place is not to get the colours of the one beside it
    for (o, _) in out.iter_mut().zip(&away).filter(|(o, &a)| a && o.area == 255) {
        o.area = 254;
    }
    widen(&mut out, w, h);
    out.into_iter().map(|s| (s.area == 0).then_some((s.at, s.span))).collect()
}

/// What lies just outside a face shows at its edge when the picture is seen from afar: it becomes as what is beside it.
fn widen(out: &mut [Spot], w: usize, h: usize) {
    let mut edge: Vec<usize> = (0..w * h).filter(|&i| out[i].area < 254).collect();
    for _ in 0..6 {
        let mut next = Vec::new();
        for i in edge {
            let (x, y) = (i % w, i / w);
            for n in [y * w + (x + 1) % w, y * w + (x + w - 1) % w, (y + 1) % h * w + x, (y + h - 1) % h * w + x] {
                if out[n].area == 255 {
                    out[n] = out[i];
                    next.push(n);
                }
            }
        }
        edge = next;
    }
}

/// The picture of a shader's faces and that of how rough (green) and metallic (blue) they are, as PNG. `eight` are the materials
/// of the areas, and one more for an area that has none. `clear` is 1 for a cloth with holes and 2 for one that is seen through.
fn paint(faces: &[&model::Geometry], maps: &Maps, eight: &[Option<Material>], weapon: bool, clear: u8, most: usize) -> Result<(Vec<u8>, Vec<u8>)> {
    let sizes = [&maps.wear, &maps.layers, &maps.areas].into_iter().flatten().map(|s| (s.0[0].0, s.0[0].1));
    let (w, h) = sizes.fold((256, 256), |a, b| (a.0.max(b.0), a.1.max(b.1)));
    let (w, h) = (w.min(most), h.min(most));
    let spots = lay_out(faces, w, h);
    let (mut colours, mut rest) = (vec![0u8; 4 * w * h], vec![0u8; 4 * w * h]);
    let spare = eight.last().and_then(Option::as_ref).context("no material")?;
    let span = 1.0 / w.max(h) as f32;
    colours.par_chunks_exact_mut(4 * w).zip(rest.par_chunks_exact_mut(4 * w)).enumerate().for_each(|(y, (row, other))| {
        for x in 0..w {
            let (s, here) = (&spots[y * w + x], [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32]);
            let see = |m: &Option<Sheet>, none: [f32; 4]| m.as_ref().map_or(none, |m| m.at(here, span));
            let area = if s.area < ASK { s.area } else { maps.areas.as_ref().map_or(0, |a| {
                // a number is not to be mixed with the one beside it
                let (w, h, p) = &a.0[0];
                p[((here[1] * *h as f32) as usize).min(h - 1) * w + ((here[0] * *w as f32) as usize).min(w - 1)][0] >> 2
            }) };
            let m = eight[..eight.len() - 1].get(area as usize).and_then(Option::as_ref).unwrap_or(spare);
            let wear = see(&maps.wear, [0.0, 0.5, 0.5, 1.0]);
            let l = m.look(s.at, s.span, wear, see(&maps.layers, [0.0, 0.5, 0.5, 1.0]), weapon);
            let a = match clear {
                0 => 255,
                1 => if wear[3].min(l.cover) < 0.5 { 0 } else { 255 },
                _ => (wear[3] * l.cover * 255.0).round() as u8,
            };
            row[4 * x..4 * x + 4].copy_from_slice(&[shown(l.colour[0]), shown(l.colour[1]), shown(l.colour[2]), a]);
            other[4 * x..4 * x + 4].copy_from_slice(&[0, (l.rough * 255.0).round() as u8, (l.metal * 255.0).round() as u8, 255]);
        }
    });
    let (a, b) = rayon::join(|| picture::quick_png(w as u32, h as u32, &colours), || picture::quick_png(w as u32, h as u32, &rest));
    Ok((a?, b?))
}

/// The presets of weapons and of clothes, read once a run.
static SURFACES: std::sync::Mutex<[Option<Surfaces>; 2]> = std::sync::Mutex::new([None, None]);

/// The colourways of a garment besides how its own pictures show it: the presets of `pedgarmentpresets_v2` that the characters'
/// kits dress it in (an item that wears a garment through its parent names its own), in the order they are found, each once.
pub fn colourways(ctx: &Ctx, game: &Path, name: &str) -> Vec<u32> {
    static WAYS: std::sync::OnceLock<HashMap<u64, Vec<u32>>> = std::sync::OnceLock::new();
    let mut all = SURFACES.lock().unwrap();
    let s = all[0].get_or_insert_with(|| Surfaces::open(ctx, game, false));
    let ways = WAYS.get_or_init(|| {
        let mut ways: HashMap<u64, Vec<u32>> = HashMap::new();
        for p in looks::wardrobe(ctx, game).people.iter().flat_map(|w| w.1.iter().flatten()) {
            if p.preset != 0 && s.clothes.as_ref().is_some_and(|c| c.has(p.preset)) {
                let all = ways.entry(p.model).or_default();
                if !all.contains(&p.preset) {
                    all.push(p.preset);
                }
            }
        }
        ways
    });
    let mut out = s.colourways(name);
    for &p in ways.get(&nyxara_core::hash::name64(model::part_stem(name))).into_iter().flatten() {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// What `convert` and `serve` use: a model's drawables with the colours it has in the game, where its shaders name no picture.
/// `own` is how one character wears it; without it, the first way that is found.
#[allow(clippy::too_many_arguments)]
pub fn finish(ctx: &Ctx, game: &Path, ds: &mut [model::Drawable], data: &[u8], virt: usize, name: &str, own: Option<Part>, stores: &mut Stores) {
    model::settle_terrain(ds, data, virt, stores);
    let bare = |d: &model::Drawable| d.geometries.iter().any(|g| !g.indices.is_empty() && !d.diffuse.get(g.shader).copied().flatten().is_some_and(|h| stores.holds(h)));
    let bare = ds.iter().any(bare);
    // a head or a hand: the picture its kit gives it, else the one named after the part
    if let Some(kits) = looks::kits(ctx, game).filter(|_| bare && !is_weapon(name)) {
        let (kit, set) = (own.map(|p| p.colour).filter(|&c| c != 0).or_else(|| model::kit_albedo(&kits, name, data)).or_else(|| looks::worn(ctx, game, name).map(|p| p.colour)), model::part_albedo(name, data));
        let shaders = model::shader_textures(data, virt).unwrap_or_default();
        // what the kit has painted of layers is not shown with a picture that is named after it
        let layered = own.or_else(|| looks::worn(ctx, game, name)).filter(|p| p.preset != 0 && p.colour == STAND_IN).is_some_and(|p| {
            SURFACES.lock().unwrap()[0].get_or_insert_with(|| Surfaces::open(ctx, game, false)).clothes.as_ref().is_some_and(|c| c.has(p.preset))
        });
        let face = model::face_albedos(name).into_iter().find(|&h| stores.holds(h));
        for (i, d) in ds.iter_mut().enumerate() {
            for (k, t) in d.diffuse.iter_mut().enumerate().filter(|(_, t)| !t.is_some_and(|h| stores.holds(h))) {
                // a shader without any texture gets all of them from the kit; one of layers has a black stand-in there
                let bare = shaders.get(i).and_then(|s| s.get(k)).is_some_and(Vec::is_empty);
                *t = face.or_else(|| kit.filter(|&h| (t.is_some() || bare) && h != STAND_IN && h != FACE_MASK && stores.holds(h)).or_else(|| set.filter(|&h| stores.holds(h) && !(layered && shaders.get(i).and_then(|s| s.get(k)).is_some_and(|m| m.iter().any(|m| m.0 == LAYERS)))))).or(*t);
            }
        }
    }
    if !is_weapon(name) {
        zones::finish(ctx, game, ds, data, virt, name, own.or_else(|| looks::worn(ctx, game, name)), stores);
    }
    if bare && model::shader_textures(data, virt).is_ok_and(|s| s.iter().flatten().flatten().any(|m| m.0 == LAYERS)) {
        let weapon = is_weapon(name);
        let mut all = SURFACES.lock().unwrap();
        let s = all[weapon as usize].get_or_insert_with(|| Surfaces::open(ctx, game, weapon));
        if let Err(e) = s.dress(ds, data, virt, name, own.or_else(|| looks::worn(ctx, game, name).filter(|_| !weapon)), stores) {
            eprintln!("{name}: {e:#}: it comes out without its colours");
        }
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::surface::*;
    use nyxara_formats::picture::Picture;

    fn presets() -> Presets {
        let tint = |i, a, c: [u8; 3]| (id("tiletint"), i, a, [c[0], c[1], c[2], 255]);
        let v = |colours, numbers| Values4 { colours, numbers, ..Default::default() };
        Presets {
            tiles: HashMap::from([(1, v(vec![], vec![(id("tilemetallic"), 255, 255, 0.5), (id("tilescale"), 255, 255, 16.0)]))]),
            materials: HashMap::from([(5, (1, v(vec![tint(0, 255, [9; 3])], vec![(id("tilescale"), 255, 255, 20.0)])))]),
            presets: HashMap::from([(7, ([5, 5, 5, 5, 5, 5, 5, 0], [0; 8], v(vec![tint(0, 3, [200, 0, 0]), tint(2, 255, [4; 3])], vec![])))]),
        }
    }

    #[test]
    fn a_presets_own_value_wins_over_its_materials_and_the_tiles() {
        let p = presets();
        let m = |area| p.material(7, area, None, &mut |_| None);
        let (a, b) = (m(0).unwrap(), m(3).unwrap());
        assert_eq!((shown(a.tints[0].unwrap().0 .0[1][0]), shown(b.tints[0].unwrap().0 .0[1][0]), shown(b.tints[1].unwrap().0 .0[1][1])), (9, 200, 4));
        assert_eq!((a.place.scale, a.metal), ([20.0; 2], 0.5));
        assert!(m(7).is_none() && p.material(8, 0, None, &mut |_| None).is_none());
    }

    #[test]
    fn the_names_of_parameters_are_their_joaat() {
        assert_eq!((id("tiletint"), id("speculartex2"), id("materialid"), id("speculartex")), (0xF574_261B, LAYERS, AREAS, WEAR));
    }

    /// Two squares side by side, whose vertices name the materials 0 and 3.
    fn squares(marks: [u8; 2]) -> model::Geometry {
        let mut g = model::Geometry { uvs: Some(Vec::new()), ..Default::default() };
        for (k, m) in marks.iter().enumerate() {
            let x = 0.5 * k as f32;
            let b = g.positions.len() as u32;
            for p in [[x, 0.0], [x + 0.5, 0.0], [x, 1.0], [x + 0.5, 1.0]] {
                g.positions.push([p[0], p[1], 0.0]);
                g.uvs.as_mut().unwrap().push(p);
                g.marks.push([255, m << 2 | 2, 0, 0]);
            }
            g.indices.extend([b, b + 1, b + 2, b + 2, b + 1, b + 3]);
        }
        g.sheets[0] = g.uvs.clone().unwrap();
        g
    }

    fn eight() -> Vec<Option<Material>> {
        let p = presets();
        (0..8).chain([0]).map(|a| p.material(7, a, Some(0.0), &mut |_| None)).collect()
    }

    #[test]
    fn without_a_map_of_areas_the_vertices_say_the_material() {
        let g = squares([0, 3]);
        let (png, rest) = paint(&[&g], &Maps { wear: None, layers: None, areas: None }, &eight(), true, 0, 256).unwrap();
        let (a, b) = (Picture::read(&png).unwrap(), Picture::read(&rest).unwrap());
        let at = |i: &Picture, x: usize| { let o = 4 * (128 * i.width as usize + x); [i.bytes[o], i.bytes[o + 1], i.bytes[o + 2], i.bytes[o + 3]] };
        assert!(at(&a, 40)[0] < 30 && at(&a, 200)[0] > 180 && at(&a, 200)[1] < 10, "{:?} {:?}", at(&a, 40), at(&a, 200));
        assert_eq!((at(&b, 40)[2], at(&a, 40)[3]), (128, 255));
    }

    #[test]
    fn a_map_of_areas_counts_where_the_vertices_were_left_white() {
        let g = squares([63, 63]);
        let areas = Sheet::new(2, 1, &[2, 2, 2, 255, 14, 14, 14, 255]);
        let (png, _) = paint(&[&g], &Maps { wear: None, layers: None, areas: Some(areas) }, &eight(), true, 0, 256).unwrap();
        let i = Picture::read(&png).unwrap();
        assert!(i.bytes[4 * (128 * 256 + 40)] < 30 && i.bytes[4 * (128 * 256 + 200)] > 180);
        // a cartridge names the map of another one: its vertices are right
        let areas = Sheet::new(1, 1, &[14, 14, 14, 255]);
        let (png, _) = paint(&[&squares([0, 0])], &Maps { wear: None, layers: None, areas: Some(areas) }, &eight(), true, 0, 256).unwrap();
        assert!(Picture::read(&png).unwrap().bytes[4 * (128 * 256 + 40)] < 30);
    }

    #[test]
    fn faces_of_two_materials_on_one_place_get_a_picture_each() {
        let mut g = squares([0, 3]);
        g.uvs = Some(g.uvs.unwrap().into_iter().map(|u| [u[0] % 0.5 * 2.0, u[1]]).collect());
        for i in [1, 3, 5, 7] {
            g.uvs.as_mut().unwrap()[i][0] = 1.0;
        }
        for i in [0, 2, 4, 6] {
            g.uvs.as_mut().unwrap()[i][0] = 0.0;
        }
        let drawable = |g| model::Drawable { geometries: vec![g], diffuse: vec![None], bump: vec![Some(5)], shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: Vec::new(), bones: Vec::new(), name: String::new(), ..Default::default() };
        let mut d = drawable(g);
        assert_eq!(apart(&mut d, 0), [0, 1]);
        assert_eq!((d.geometries.iter().map(|g| (g.shader, g.indices.len())).collect::<Vec<_>>(), d.bump.clone()), (vec![(0, 6), (1, 6)], vec![Some(5); 2]));
        // beside each other they stay one shape
        let mut d = drawable(squares([0, 3]));
        assert_eq!((apart(&mut d, 0), d.geometries.len()), (vec![0], 1));
    }

    #[test]
    fn what_is_engraved_has_its_own_colour_and_cloth_with_holes_has_holes() {
        let mut m = Material::plain();
        m.engraved = [Some(Engraving { colour: [0.0, 1.0, 0.0], strength: 1.0, rough: 0.0, metal: 1.0 }), Some(Engraving { colour: [1.0, 0.0, 0.0], strength: 1.0, rough: 0.0, metal: 0.0 })];
        let l = m.look([0.0; 2], 0.0, [0.0, 0.5, 1.0, 1.0], [0.0, 0.5, 0.5, 1.0], true);
        assert!(l.colour[1] > 0.95 && l.colour[0] < 0.05 && l.metal > 0.95);
        // under the middle it is the mark of the safety
        let l = m.look([0.0; 2], 0.0, [0.0, 0.5, 0.0, 1.0], [0.0, 0.5, 0.5, 1.0], true);
        assert!(l.colour[0] > 0.95 && l.colour[1] < 0.05);
        let l = m.look([0.0; 2], 0.0, [0.0, 0.5, 0.5, 1.0], [0.0, 0.5, 0.5, 1.0], true);
        assert!((l.colour[0] - l.colour[1]).abs() < 1e-6 && l.metal == 0.0);
        let holes = Sheet::new(2, 1, &[0, 128, 128, 255, 0, 128, 128, 0]);
        let (png, _) = paint(&[&squares([0, 0])], &Maps { wear: Some(holes), layers: None, areas: None }, &eight(), false, 1, 256).unwrap();
        let i = Picture::read(&png).unwrap();
        assert_eq!((i.bytes[4 * (128 * 256 + 40) + 3], i.bytes[4 * (128 * 256 + 200) + 3]), (255, 0));
    }

    /// A preset as weapons have them: bare metal under black paint, and mud.
    fn weapon() -> Presets {
        let c = |name, i, c| (id(name), i, 255, c);
        let n = |name, i, v| (id(name), i, 255, v);
        let own = Values4 {
            colours: vec![c("tiletint", 0, [30, 30, 30, 255]), c("tiletint", 1, [90, 90, 90, 255]), c("abrasioncolor", 255, [250, 250, 250, 255]), c("dirttint", 0, [120, 60, 0, 0]), c("dirttint", 1, [120, 60, 0, 255]), c("dirtcontrol", 255, [0, 255, 0, 255])],
            numbers: vec![n("abrasionthreshold", 0, 0.0), n("abrasionthreshold", 1, 0.7), n("abrasionthresholdrange", 0, 0.6), n("abrasionthresholdrange", 1, 0.25), n("abrasionmapblendamount", 0, 1.0), n("abrasionmapblendamount", 1, 1.0), n("abrasionmetallic", 255, 1.0),
                n("abrasionroughness", 255, 0.25), n("dirtmapblendamount", 0, 1.0), n("dirtmapblendamount", 1, 0.5)],
            ..Default::default()
        };
        Presets { presets: HashMap::from([(7, ([5; 8], [0; 8], own))]), materials: HashMap::from([(5, (1, Values4::default()))]), tiles: HashMap::from([(1, Values4::default())]) }
    }

    #[test]
    fn a_worn_weapon_is_bare_at_its_edges_and_dirty_in_its_grooves() {
        let p = weapon();
        let at = |worn: f32, edge: f32, groove: f32| p.material(7, 0, Some(worn), &mut |_| None).unwrap().look([0.0; 2], 0.0, [edge, 0.5, 0.5, 1.0], [groove, 0.5, 0.5, 1.0], true);
        // a new one: a little of the metal on its sharpest edges only, and mud one sees through altogether
        let (flat, edge, sharp) = (at(0.0, 0.0, 1.0), at(0.0, 0.3, 0.0), at(0.0, 1.0, 0.0));
        assert!(flat.colour[0] < 0.02 && edge.colour[0] < 0.02 && (0.3..0.7).contains(&sharp.colour[0]), "{:?} {:?} {:?}", flat.colour, edge.colour, sharp.colour);
        // a worn one: bare metal at every edge, paint where it is flat, lighter than it was
        let (flat, edge) = (at(1.0, 0.0, 0.0), at(1.0, 0.6, 0.0));
        assert!(edge.colour[0] > 0.9 && edge.metal > 0.95 && (edge.rough - 0.25).abs() < 0.02 && (0.08..0.12).contains(&flat.colour[0]) && flat.metal == 0.0);
        let mud = at(1.0, 0.0, 1.0);
        assert!(mud.colour[0] > 1.3 * mud.colour[2] && mud.rough > flat.rough - 1e-6);
        // half worn is between the two
        let half = at(0.5, 0.6, 0.0).colour[0];
        assert!(half > at(0.0, 0.6, 0.0).colour[0] && half < edge.colour[0], "{half}");
        // clothes have neither
        assert!(p.material(7, 0, None, &mut |_| None).is_some_and(|m| m.rubbed.is_none() && m.dirt.is_none()));
    }

    #[test]
    fn how_worn_is_put_back() {
        let now = || WORN.with(|w| w.get());
        assert_eq!((worn(7.0, || (now(), worn(0.25, now), now())), now(), worn(f32::NAN, now)), ((1.0, 0.25, 1.0), 0.0, 0.0));
    }

    #[test]
    fn a_skin_has_its_places_on_the_other_sets() {
        // the first square lies on set 3, the second away from it
        let mut g = squares([0, 0]);
        g.sheets[2] = g.uvs.as_ref().unwrap().iter().enumerate().map(|(i, u)| if i < 4 { [u[0] * 2.0, u[1]] } else { [-5.0, -5.0] }).collect();
        let p = places(&[&g], 2, 64, 64);
        let (a, b) = (p[32 * 64 + 16], p[32 * 64 + 48]);
        assert!(a.is_some_and(|(at, span)| (at[0] - 0.515).abs() < 0.01 && (at[1] - 0.508).abs() < 0.01 && span > 0.0) && b.is_none(), "{a:?} {b:?}");
        assert!(p[32 * 64 + 33].is_none(), "a face without a place gets none from its neighbour");
        assert!(places(&[&g], 1, 64, 64).iter().all(Option::is_none));
    }

    #[test]
    fn weapons_are_told_by_their_name() {
        assert!(is_weapon("models/w_me_bat_01_hi.zft") && !is_weapon("shirt_fr1_000.zdd"));
    }
}
