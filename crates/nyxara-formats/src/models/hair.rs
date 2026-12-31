//! Hair, beards, brows, lashes and fur. The game keeps no surface for them, only guide strands (`.zsm`, in
//! `characters_secondary_motion.rpf`) between which it grows the rest while it draws. This makes ribbons of them that any
//! viewer can draw.
//!
//! The table of a file starts on a multiple of 16; its u32s are places counted from the table itself. For each guide: +0x00 four
//! bytes (how many hairs are in the bundle around it, and how wide that is in millimeters), +0x0C three limits (a hair draws a
//! number, and how many limits it reaches is which of the four colours of its dye it has), +0x10 eight bones and +0x14 their
//! weights, of 255. For each triangle: +0x40 its three guides (u16) and +0x48 four bytes (single hairs in it, hairs in bundles,
//! bundles). +0x44 the points (x, y, z and a fourth, as half floats, in the space of the body). +0x58 has the guides and the
//! triangles (u16) and +0x5C the points of a guide (u8 or u32).
//! Hair that swings also has three lists for that at +0x34 to +0x3C: four bytes for each point, two for each point, four for each
//! stretch (0 when there is none). In hair that keeps still (brows, lashes, stubble, short cuts, most plaits) those three are 0, and +0x54 has the number
//! of all points, times 256. The bones' hashes are at the front of the file: their number at +0x98, the reference at +0xA0.
//!
//! The dyes: `hair_color_presets_database` gives each preset four colours of `hair_color_database`, and each of those is a ramp
//! of four, from root to tip, with a curve. What the lists mean was found by looking at them, and with public
//! notes on the format; the code is our own.
//!
//! `shape.rs` has how single hairs wave and curl. What is grown here becomes ribbons, to look at, or `cards.rs` makes a few
//! hundred textured cards of it for games, or `curves.rs` writes the hairs themselves for programs that draw hair.

pub mod cards;
pub mod curves;
mod shape;

use nyxara_core::error::{Context, Result};
use nyxara_formats::model::{Drawable, Geometry, More};
use nyxara_formats::surface::linear;
use std::collections::HashMap;

/// Light runs along hairs as a band.
const HAIRS: More = More { coat: [0.0; 2], sheen: None, gloss: None, brushed: [0.7, std::f32::consts::FRAC_PI_2], shimmer: 0.0, through: 0.0, glow: None };

#[derive(Default)]
pub struct Strands {
    pub guides: usize,
    pub points: usize,
    pub triangles: Vec<[u16; 3]>,
    /// For each triangle: single hairs in it, hairs in bundles, bundles.
    pub grown: Vec<[u8; 3]>,
    /// The points of the first guide, then those of the second.
    pub at: Vec<[f32; 3]>,
    /// For each guide: the hairs of its bundle, how wide that is (millimeters), and the limits of its colours.
    pub bundles: Vec<([u8; 2], [u8; 3])>,
    /// The hashes of the bones it hangs on, and which of them each guide follows, with weights.
    pub bones: Vec<u32>,
    pub held: Vec<([u8; 8], [u8; 8])>,
    /// Where the root of each guide is on the picture of the skin, or nothing.
    pub uvs: Vec<[f32; 2]>,
    shape: shape::Shape,
}

/// The bones that a hair follows, places on a skeleton, and how much each, of 255.
type Follows = ([u16; 8], [u8; 8]);

/// A hair that has grown.
#[derive(Clone, Default)]
pub struct Hair {
    pub line: Vec<[f32; 3]>,
    /// For each point its colour, linear, and how wide the hair is there, in metres.
    pub colours: Vec<[f32; 3]>,
    pub widths: Vec<f32>,
    /// Where its root is on the picture of the skin.
    pub uv: [f32; 2],
    /// Which of the four colours of its dye it has.
    pub which: u8,
    /// The number of the bundle it is in, from 1, or 0 for one that stands alone.
    pub bundle: u32,
    pub follows: Option<Follows>,
}

/// All hair of one part of a character.
pub struct Grown {
    pub name: String,
    pub hairs: Vec<Hair>,
    /// The lines between which it grew.
    pub guides: Vec<Vec<[f32; 3]>>,
    /// The middle of the head, or of what it grows on.
    pub middle: [f32; 3],
}

/// What hair is made into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum As {
    /// A ribbon for each hair, or for a few if there are too many.
    #[default]
    Ribbons,
    /// A few hundred cards with a picture of hairs.
    Cards,
    /// Every hair as a line.
    Hairs,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize)
}

pub fn strands(d: &[u8]) -> Option<Strands> {
    (0x180..0x500.min(d.len())).step_by(16).find_map(|t| table(d, t))
}

/// The strands of the table at `t`, when there is one: its lists have to end where the next begin, or, in hair that keeps still,
/// be none, with the number of points given.
fn table(d: &[u8], t: usize) -> Option<Strands> {
    let at = |i: usize| u32_at(d, t + 4 * i);
    let (guides, faces, points) = (u16_at(d, t + 0x58)? as usize, u16_at(d, t + 0x5A)? as usize, u32_at(d, t + 0x5C)? & 0xFF);
    let whole = guides * points;
    if !(1..=8192).contains(&guides) || points < 2 {
        return None;
    }
    let swings = at(13)? != 0 && at(14)? == at(13)? + 4 * whole && (at(15)? == 0 || at(15)? == at(14)? + (2 * whole).next_multiple_of(4));
    let still = (at(13)?, at(14)?, at(15)?) == (0, 0, 0) && at(21)? >> 8 == whole;
    if !swings && !still {
        return None;
    }
    let list = |i: usize, bytes: usize| d.get(t + at(i)?..)?.get(..bytes);
    let half = |b: &[u8]| half::f16::from_le_bytes([b[0], b[1]]).to_f32();
    let places: Vec<[f32; 3]> = list(17, 8 * whole)?.chunks_exact(8).map(|p| [half(p), half(&p[2..]), half(&p[4..])]).collect();
    if places.iter().flatten().any(|v| !v.is_finite() || v.abs() > 50.0) {
        return None;
    }
    let grown = list(18, 4 * faces).unwrap_or(&[]);
    let (triangles, grown) = list(16, 6 * faces)?
        .chunks_exact(6)
        .enumerate()
        .map(|(i, c)| ([0, 2, 4].map(|k| u16::from_le_bytes([c[k], c[k + 1]])), grown.get(4 * i..4 * i + 3).map_or([0; 3], |g| [g[0], g[1], g[2]])))
        .filter(|f| f.0.iter().all(|&g| (g as usize) < guides))
        .unzip();
    let four = |i: usize| list(i, 4 * guides).filter(|_| at(i) != Some(0) || i == 0);
    let (sizes, limits) = (four(0).unwrap_or(&[]), four(3).unwrap_or(&[]));
    let bundles = (0..guides).map(|g| (sizes.get(4 * g..4 * g + 2).map_or([0; 2], |b| [b[0], b[1]]), limits.get(4 * g..4 * g + 3).map_or([255; 3], |b| [b[0], b[1], b[2]]))).collect();
    let bones: Vec<u32> = u32_at(d, 0x98).filter(|&n| n <= 256).and_then(|n| d.get(u32_at(d, 0xA0)? & 0x0FFF_FFFF..)?.get(..4 * n)).map_or(Vec::new(), |b| b.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect());
    let held = match (list(4, 8 * guides).filter(|_| at(4) != Some(0)), list(5, 8 * guides).filter(|_| at(5) != Some(0))) {
        (Some(b), Some(w)) => b.chunks_exact(8).zip(w.chunks_exact(8)).map(|(b, w)| (b.try_into().unwrap(), w.try_into().unwrap())).collect(),
        _ => Vec::new(),
    };
    let uvs = list(2, 4 * guides).filter(|_| at(2) != Some(0)).map_or(Vec::new(), |b| b.chunks_exact(4).map(|b| [half(b), half(&b[2..])]).collect());
    let shape = shape::Shape::read(d, t, guides, |number, bytes| list(number, bytes).filter(|_| at(number) != Some(0)).map(<[u8]>::to_vec));
    Some(Strands { guides, points, triangles, grown, at: places, bundles, bones, held, uvs, shape })
}

/// The colours of a dye: for each of the four a hair may have, nine steps from its root to its tip, linear.
#[derive(Clone)]
pub struct Dye([[[f32; 3]; 9]; 4]);

impl Dye {
    pub fn plain(c: [f32; 3]) -> Dye {
        Dye([[c.map(linear); 9]; 4])
    }

    fn at(&self, which: usize, along: f32) -> [f32; 3] {
        let (r, x) = (&self.0[which.min(3)], along.clamp(0.0, 1.0) * 8.0);
        let (i, t) = ((x as usize).min(7), x - (x as usize).min(7) as f32);
        [0, 1, 2].map(|k| r[i][k] + (r[i + 1][k] - r[i][k]) * t)
    }

    /// The two colours of the skin under hair of the colour `which`: its root, and that of most hairs, or a little further up.
    pub fn roots(&self, which: usize) -> [[f32; 3]; 2] {
        let (own, first) = (self.0[which.min(3)][0], self.0[0][0]);
        [own, if first != own { first } else { self.at(which, 0.25) }]
    }
}

/// Gives fur the colours of the coat it grows from, which has the animal's markings: each hair those of the picture where its
/// root is. `skin` is what the fur grows on, with its pictures (width, height, RGBA). The hairs keep how light they are.
pub fn coat<'a>(fur: impl Iterator<Item = &'a mut Hair>, skin: &[(&Geometry, (u32, u32, &[u8]))]) {
    let all = || skin.iter().flat_map(|s| &s.0.positions);
    let (low, high) = all().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), p| ([0, 1, 2].map(|k| a[k].min(p[k])), [0, 1, 2].map(|k| b[k].max(p[k]))));
    let step = (0..3).map(|k| (high[k] - low[k]) / 300.0).fold(0.004, f32::max);
    if !step.is_finite() {
        return;
    }
    let cell = |p: [f32; 3]| p.map(|v| (v / (2.0 * step)).floor() as i32);
    // places all over the skin, no further apart than a step, with the colour each has
    let mut spots: HashMap<[i32; 3], Vec<([f32; 3], [f32; 3])>> = HashMap::new();
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for (g, (w, h, px)) in skin {
        let Some(uvs) = g.uvs.as_ref().filter(|u| u.len() == g.positions.len() && *w > 0 && *h > 0) else { continue };
        for t in g.indices.chunks_exact(3) {
            let t = [t[0] as usize, t[1] as usize, t[2] as usize];
            if t.iter().any(|&i| i >= uvs.len()) {
                continue;
            }
            let p = t.map(|i| g.positions[i]);
            let far = (0..3).map(|i| { let d = sub(p[i], p[(i + 1) % 3]); dot(d, d).sqrt() }).fold(0.0, f32::max);
            let parts = ((far / step).ceil() as usize).clamp(1, 500);
            for i in 0..parts {
                for j in 0..parts - i {
                    let b = [(i as f32 + 1.0 / 3.0) / parts as f32, (j as f32 + 1.0 / 3.0) / parts as f32];
                    let b = [b[0], b[1], 1.0 - b[0] - b[1]];
                    let mix = |v: [f32; 3]| v[0] * b[0] + v[1] * b[1] + v[2] * b[2];
                    let uv = [0, 1].map(|k| mix(t.map(|i| uvs[i][k])).rem_euclid(1.0));
                    let at = (((uv[1] * *h as f32) as usize).min(*h as usize - 1) * *w as usize + ((uv[0] * *w as f32) as usize).min(*w as usize - 1)) * 4;
                    let Some(c) = px.get(at..at + 3) else { continue };
                    let c = [0, 1, 2].map(|k| linear(c[k] as f32 / 255.0));
                    let place = [0, 1, 2].map(|k| mix(p.map(|p| p[k])));
                    spots.entry(cell(place)).or_default().push((place, c));
                    sum = [0, 1, 2].map(|k| sum[k] + c[k]);
                    n += 1.0;
                }
            }
        }
    }
    if n == 0.0 {
        return;
    }
    let mean = sum.map(|v| v / n);
    let under = |p: [f32; 3]| {
        let c = cell(p);
        let near = (0..27).filter_map(|i| spots.get(&[c[0] + i % 3 - 1, c[1] + i / 3 % 3 - 1, c[2] + i / 9 - 1])).flatten();
        near.map(|s| { let d = sub(s.0, p); (dot(d, d), s.1) }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(mean, |s| s.1)
    };
    for hair in fur {
        let own = under(hair.line[0]);
        for colour in &mut hair.colours {
            *colour = [0, 1, 2].map(|k| (colour[k] * own[k]).min(1.0));
        }
    }
}

/// The dyes of the game by the joaat of their name, from the XML of its two tables (`rbf::to_xml`).
pub fn dyes(colours: &str, presets: &str) -> Result<HashMap<u32, Dye>> {
    let number = |s: &str| s.rsplit(':').next().and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
    let doc = roxmltree::Document::parse(colours).context("the hair colours")?;
    let mut ramps: HashMap<String, [[f32; 3]; 9]> = HashMap::new();
    for e in doc.descendants().filter(|e| e.has_tag_name("Item")) {
        let Some(name) = e.attribute("key") else { continue };
        let child = |n: &str| e.children().find(|c| c.has_tag_name(n));
        let stops: Vec<[f32; 3]> = ["Color0", "Color1", "Color2", "Color3"].iter().filter_map(|n| child(n).map(|c| ["x", "y", "z"].map(|a| c.attribute(a).and_then(number).unwrap_or(0.0)))).collect();
        if stops.len() != 4 {
            continue;
        }
        let bytes: Vec<u8> = child("ColorBezierPoints").and_then(|c| c.descendants().find_map(|t| t.text().filter(|t| t.len() > 60))).map_or(Vec::new(), |t| t.split_whitespace().filter_map(|b| u8::from_str_radix(b, 16).ok()).collect());
        let points: Vec<[f32; 2]> = bytes.chunks_exact(8).map(|b| [0, 4].map(|o| f32::from_le_bytes(b[o..o + 4].try_into().unwrap()))).collect();
        ramps.insert(name.to_ascii_lowercase(), std::array::from_fn(|i| {
            let x = 3.0 * curve(&points, i as f32 / 8.0).clamp(0.0, 1.0);
            let (a, t) = ((x as usize).min(2), x - (x as usize).min(2) as f32);
            [0, 1, 2].map(|k| linear(stops[a][k]) + (linear(stops[a + 1][k]) - linear(stops[a][k])) * t)
        }));
    }
    let doc = roxmltree::Document::parse(presets).context("the presets of hair colours")?;
    let mut out = HashMap::new();
    for e in doc.descendants().filter(|e| e.has_tag_name("Item")) {
        let Some(name) = e.attribute("key") else { continue };
        let Some(list) = e.children().find(|c| c.has_tag_name("Colors")) else { continue };
        let four: Vec<_> = list.children().filter_map(|c| ramps.get(&c.text()?.trim().to_ascii_lowercase())).collect();
        if let Some(first) = four.first() {
            out.insert(nyxara_core::hash::joaat(&name.to_ascii_lowercase()), Dye(std::array::from_fn(|i| **four.get(i).unwrap_or(first))));
        }
    }
    Ok(out)
}

/// The height at `x` of a line of cubic Bezier pieces that share their ends; `x` itself when it is none.
fn curve(p: &[[f32; 2]], x: f32) -> f32 {
    for q in (0..p.len().saturating_sub(3)).step_by(3).map(|i| &p[i..i + 4]) {
        if x <= q[3][0] || q[3][0] >= 1.0 {
            let at = |t: f32, k: usize| { let s = 1.0 - t; s * s * s * q[0][k] + 3.0 * s * s * t * q[1][k] + 3.0 * s * t * t * q[2][k] + t * t * t * q[3][k] };
            let (mut a, mut b) = (0.0f32, 1.0f32);
            for _ in 0..20 {
                let m = (a + b) / 2.0;
                if at(m, 0) < x { a = m } else { b = m }
            }
            return at((a + b) / 2.0, 1);
        }
    }
    p.last().filter(|_| p.len() > 3).map_or(x, |l| l[1])
}

/// How a kind of hair is drawn: how many hairs at most, and how wide one is.
struct Kind {
    most: f32,
    wide: f32,
}

fn kind(name: &str) -> Kind {
    if name.contains("brows") {
        Kind { most: 3000.0, wide: 0.00022 }
    } else if name.contains("lashes") {
        Kind { most: 1200.0, wide: 0.00024 }
    } else if name.contains("beard") || name.contains("mustache") || name.contains("stubble") {
        Kind { most: 9000.0, wide: 0.0005 }
    } else {
        Kind { most: 17000.0, wide: 0.0009 }
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 1e-9 { a.map(|v| v / l) } else { [0.0, 0.0, 1.0] }
}

/// Numbers that look drawn by chance and are the same each time.
struct Chance(u32);

impl Chance {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    /// A whole number whose mean is `v`.
    fn whole(&mut self, v: f32) -> usize {
        (v + self.next()) as usize
    }
}

/// What is on a head, seen from its middle: how far its inner side is, by direction (the two halves of an octahedron, unfolded
/// to a square). Hair is pressed under it.
pub struct Cap {
    middle: [f32; 3],
    inner: Vec<f32>,
}

impl Cap {
    const WIDE: usize = 56;

    fn cell(d: [f32; 3]) -> usize {
        let l = d.iter().map(|v| v.abs()).sum::<f32>().max(1e-9);
        let (x, y) = (d[0] / l, d[1] / l);
        let (x, y) = if d[2] < 0.0 { ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)) } else { (x, y) };
        let place = |v: f32| (((v + 1.0) / 2.0 * Self::WIDE as f32) as usize).min(Self::WIDE - 1);
        place(y) * Self::WIDE + place(x)
    }

    pub fn of<'a>(worn: impl Iterator<Item = &'a Geometry>, middle: [f32; 3]) -> Option<Cap> {
        let mut inner = vec![f32::INFINITY; Self::WIDE * Self::WIDE];
        for g in worn {
            for t in g.indices.chunks_exact(3) {
                let Some([a, b, c]) = (|| Some([*g.positions.get(t[0] as usize)?, *g.positions.get(t[1] as usize)?, *g.positions.get(t[2] as usize)?].map(|p| sub(p, middle))))() else { continue };
                let long = [sub(b, a), sub(c, a), sub(c, b)].iter().map(|e| dot(*e, *e)).fold(0.0, f32::max).sqrt();
                let n = ((long / 0.0025) as usize).clamp(1, 400);
                for i in 0..=n {
                    for j in 0..=n - i {
                        let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                        let p = [0, 1, 2].map(|k| a[k] * (1.0 - u - v) + b[k] * u + c[k] * v);
                        let near = &mut inner[Self::cell(p)];
                        *near = near.min(dot(p, p).sqrt());
                    }
                }
            }
        }
        inner.iter().any(|v| v.is_finite()).then_some(Cap { middle, inner })
    }

    /// The line of a hair, pressed under what is worn; none when all of it is covered.
    fn press(&self, mut line: Vec<[f32; 3]>) -> Option<Vec<[f32; 3]>> {
        let mut seen = false;
        for p in &mut line {
            let d = sub(*p, self.middle);
            let (far, most) = (dot(d, d).sqrt(), self.inner[Self::cell(d)]);
            seen |= !most.is_finite();
            if far > most - 0.004 {
                *p = [0, 1, 2].map(|k| self.middle[k] + d[k] * (most - 0.004).max(0.0) / far);
            }
        }
        seen.then_some(line)
    }
}

/// Where hair is on the skeleton of a character: its bones by their hash, and the one of the head for what is not there.
pub struct Held<'a> {
    pub bone: &'a (dyn Fn(u32) -> Option<u16> + Sync),
    pub head: u16,
}

/// Grows the hair of `name`, its pieces in `all`. It lies flat on a head whose middle is `middle` and follows its bones. With `every`
/// all hairs grow that the game grows, each as wide as there; without, more than can be drawn become fewer, wider ones.
pub fn grow(name: &str, all: &[Strands], middle: Option<[f32; 3]>, dye: &Dye, held: Option<&Held>, cap: Option<&Cap>, every: bool) -> Option<Grown> {
    /// More than this and no program opens the file.
    const MOST: f32 = 400_000.0;
    let k = kind(name);
    let count = |s: &Strands| s.bundles.iter().map(|b| b.0[0].max(1) as f32).sum::<f32>() + s.grown.iter().map(|g| g[0] as f32 + g[1] as f32).sum::<f32>();
    let whole: f32 = all.iter().map(count).sum();
    if whole < 1.0 {
        return None;
    }
    // a file that gives no numbers grows some between its guides anyway
    let bare = all.iter().all(|s| s.grown.iter().all(|g| g[0] == 0 && g[1] == 0));
    let faces: usize = all.iter().map(|s| s.triangles.len()).sum();
    // a curl needs many points, so there can be fewer of them
    let most = if every { MOST } else if all.iter().all(|s| s.shape.is_plain()) { k.most } else { k.most * 0.6 };
    let share = if bare { 1.0 } else { (most / whole).min(1.0) };
    let wide = if every { k.wide.min(0.0004) } else { k.wide * (1.0 / share).powf(0.7).min(2.6) };
    let middle = middle.unwrap_or_else(|| {
        let roots: Vec<[f32; 3]> = all.iter().flat_map(|s| (0..s.guides).map(|g| s.at[g * s.points])).collect();
        [0, 1, 2].map(|a| roots.iter().map(|p| p[a]).sum::<f32>() / roots.len() as f32)
    });
    let (mut hairs, mut guides) = (Vec::new(), Vec::new());
    let mut luck = Chance(0x9E37_79B9);
    let mut bundles = 0;
    for s in all {
        let guide = |i: u16| &s.at[i as usize * s.points..(i as usize + 1) * s.points];
        // a short hair needs few bends to look round, and none needs more than twelve
        let bends = |far: f32| s.points.min(if far < 0.012 { 3 } else if far < 0.05 { 5 } else if far < 0.2 { 8 } else { 12 });
        // the bones each guide follows, as places on the skeleton
        let follows: Vec<Follows> = held.map_or(Vec::new(), |h| {
            let known: Vec<u16> = s.bones.iter().map(|&b| (h.bone)(b).unwrap_or(h.head)).collect();
            (0..s.guides).map(|i| {
                let (b, w) = s.held.get(i).copied().unwrap_or(([0; 8], [255, 0, 0, 0, 0, 0, 0, 0]));
                if w.iter().all(|&w| w == 0) { ([h.head, 0, 0, 0, 0, 0, 0, 0], [255, 0, 0, 0, 0, 0, 0, 0]) } else { (b.map(|b| known.get(b as usize).copied().unwrap_or(h.head)), w) }
            }).collect()
        });
        let wide = if every && s.shape.wide > 0.0 { s.shape.wide } else { wide };
        // hairs beside one line, closer together towards the tip
        let mut bundle = |luck: &mut Chance, line: &[[f32; 3]], own: u16, uv: [f32; 2], many: usize, reach: f32| {
            let first = unit(sub(line[1], line[0]));
            let out = unit(sub(line[0], middle));
            if many > 1 { bundles += 1; }
            for _ in 0..many {
                let (a, r) = (luck.next() * std::f32::consts::TAU, reach * luck.next().sqrt());
                let x = unit(cross(first, if first[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
                let y = cross(first, x);
                let off = [0, 1, 2].map(|k| (x[k] * a.cos() + y[k] * a.sin()) * r);
                let end = line.len() - 1;
                let one: Vec<[f32; 3]> = line.iter().enumerate().map(|(i, p)| {
                    let along = unit(sub(line[(i + 1).min(end)], line[i.saturating_sub(1)]));
                    let (flat, much) = (dot(off, along), 1.0 - 0.55 * i as f32 / end as f32);
                    [0, 1, 2].map(|k| p[k] + (off[k] - along[k] * flat) * much)
                }).collect();
                let bends = bends(shape::length(&one));
                let one = s.shape.lay(&one, bends, own as usize, out, luck);
                let Some(line) = cap.map_or(Some(one.clone()), |c| c.press(one)) else { continue };
                let drawn = (luck.next() * 254.0) as u8;
                let which = s.bundles[own as usize].1.iter().filter(|&&l| drawn >= l).count();
                let last = (line.len() - 1) as f32;
                let along = || (0..line.len()).map(|i| i as f32 / last);
                hairs.push(Hair {
                    colours: along().map(|t| dye.at(which, t)).collect(),
                    widths: along().map(|t| wide * s.shape.left(t)).collect(),
                    uv, which: which as u8, bundle: if many > 1 { bundles } else { 0 }, follows: follows.get(own as usize).copied(), line,
                });
            }
        };
        let uv = |guide: u16| s.uvs.get(guide as usize).copied().unwrap_or_default();
        for (f, n) in s.triangles.iter().zip(&s.grown) {
            let [a, b, c] = f.map(guide);
            let between = |luck: &mut Chance| {
                let (mut u, mut v) = (luck.next(), luck.next());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let own = if u > v && u > 1.0 - u - v { f[1] } else if v > 1.0 - u - v { f[2] } else { f[0] };
                let root = [0, 1].map(|k| uv(f[0])[k] * (1.0 - u - v) + uv(f[1])[k] * u + uv(f[2])[k] * v);
                ((0..s.points).map(|i| [0, 1, 2].map(|x| a[i][x] * (1.0 - u - v) + b[i][x] * u + c[i][x] * v)).collect::<Vec<_>>(), own, root)
            };
            let single = if bare { luck.whole((k.most * 0.5 / faces.max(1) as f32).min(24.0)) } else { luck.whole(n[0] as f32 * share) };
            for _ in 0..single {
                let (line, own, uv) = between(&mut luck);
                bundle(&mut luck, &line, own, uv, 1, 0.0);
            }
            let many = n[1] as f32 * share;
            // so few hairs that a bundle would have none of them: fewer bundles
            let sets = (n[2] as f32).min((many / 3.0).ceil()).max(1.0);
            for _ in 0..if n[1] > 0 { sets as usize } else { 0 } {
                let (line, own, uv) = between(&mut luck);
                let much = luck.whole(many / sets);
                bundle(&mut luck, &line, own, uv, much, s.bundles[own as usize].0[1] as f32 / 1000.0);
            }
        }
        for i in 0..s.guides as u16 {
            let ([many, r], _) = s.bundles[i as usize];
            let much = luck.whole(many.max(1) as f32 * share);
            bundle(&mut luck, guide(i), i, uv(i), much, if many > 1 { r as f32 / 1000.0 } else { 0.0 });
            guides.push(guide(i).to_vec());
        }
    }
    (!hairs.is_empty()).then(|| Grown { name: name.to_string(), hairs, guides, middle })
}

/// A drawable of one shape that looks like hair.
fn drawn(name: &str, geometry: Geometry) -> Drawable {
    Drawable { geometries: vec![geometry], diffuse: vec![None], bump: vec![None], shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: vec![Some(HAIRS)], bones: Vec::new(), name: name.to_string(), ..Default::default() }
}

/// A ribbon for each hair.
pub fn ribbons(grown: &Grown) -> Drawable {
    let mut g = Geometry::default();
    let mut luck = Chance(0x51F1_5EED);
    for hair in &grown.hairs {
        let (line, n) = (&hair.line, hair.line.len());
        let far = shape::length(line);
        // a hair is as wide and as light as chance has it, and darker where the others cover it
        let (much, light, lean) = (0.75 + 0.5 * luck.next(), 0.8 + 0.4 * luck.next(), 1.1 * (luck.next() - 0.5));
        for (i, p) in line.iter().enumerate() {
            let along = unit(sub(line[(i + 1).min(n - 1)], line[i.saturating_sub(1)]));
            let side = unit(cross(along, unit(sub(*p, grown.middle))));
            let up = unit(cross(side, along));
            let (side, up) = (unit([0, 1, 2].map(|a| side[a] + up[a] * lean)), unit([0, 1, 2].map(|a| up[a] - side[a] * lean)));
            let t = i as f32 / (n - 1) as f32;
            let w = hair.widths[i] * much;
            let shade = light * if far > 0.02 { 0.5 + 0.5 * (t * 4.0).min(1.0) } else { 0.9 };
            let c = hair.colours[i].map(|v| (v * shade).min(1.0));
            for e in [-0.5, 0.5] {
                g.positions.push([0, 1, 2].map(|a| p[a] + side[a] * w * e));
                g.normals.push(unit([0, 1, 2].map(|a| up[a] + side[a] * e * 1.3)));
                g.tints.push(c);
                if let Some((joints, weights)) = hair.follows {
                    g.joints.push(joints);
                    g.weights.push(weights);
                }
            }
            if i > 0 {
                let b = g.positions.len() as u32 - 4;
                g.indices.extend([b, b + 1, b + 2, b + 2, b + 1, b + 3]);
            }
        }
    }
    drawn(&grown.name, g)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::hair::*;

    /// Three guides of four points and the triangle between them.
    fn file(swings: bool, third: bool) -> Vec<u8> {
        let (guides, points, t) = (3usize, 4usize, 0x200usize);
        let mut d = vec![0u8; 0x800];
        let whole = guides * points;
        let put = |d: &mut Vec<u8>, i: usize, v: usize| d[t + 4 * i..t + 4 * i + 4].copy_from_slice(&(v as u32).to_le_bytes());
        for (i, v) in [(0, 0x60), (3, 0x6C), (4, 0x300), (5, 0x318), (16, 0x80), (17, 0x200), (18, 0x90), (21, whole << 8), (23, points)] {
            put(&mut d, i, v);
        }
        if swings {
            for (i, v) in [(13, 0x100), (14, 0x100 + 48), (15, if third { 0x100 + 72 } else { 0 })] {
                put(&mut d, i, v);
            }
        }
        d[t + 0x58..t + 0x5C].copy_from_slice(&[guides as u8, 0, 1, 0]);
        for g in 0..guides {
            d[t + 0x60 + 4 * g..t + 0x62 + 4 * g].copy_from_slice(&[10, 4]);
            d[t + 0x6C + 4 * g..t + 0x6F + 4 * g].copy_from_slice(&[0, 0, 255]);
            (d[t + 0x300 + 8 * g], d[t + 0x318 + 8 * g]) = (g as u8 % 2, 255);
        }
        d[t + 0x80..t + 0x86].copy_from_slice(&[0, 0, 1, 0, 2, 0]);
        d[t + 0x90..t + 0x93].copy_from_slice(&[20, 40, 2]);
        d[0x98] = 2;
        d[0xA0..0xA8].copy_from_slice(&(0x5000_0000u64 + 0x100).to_le_bytes());
        d[0x100..0x108].copy_from_slice(&[7, 0, 0, 0, 8, 0, 0, 0]);
        for i in 0..guides * points {
            for (k, v) in [(i / points) as f32 * 0.1, 0.0, (i % points) as f32 * 0.05].into_iter().enumerate() {
                let o = t + 0x200 + 8 * i + 2 * k;
                d[o..o + 2].copy_from_slice(&half::f16::from_f32(v).to_le_bytes());
            }
        }
        d
    }

    #[test]
    fn fur_is_as_the_coat_under_its_roots() {
        // a square metre that is black on the left and white on the right, with a hair on each side that leans to the other
        let skin = Geometry { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]], uvs: Some(vec![[0.0, 0.0], [0.99, 0.0], [0.0, 0.99], [0.99, 0.99]]), indices: vec![0, 1, 2, 2, 1, 3], ..Default::default() };
        let hair = |x: f32, to: f32| Hair { line: vec![[x, 0.5, 0.0], [to, 0.5, 0.1]], colours: vec![[0.5; 3]; 2], ..Default::default() };
        let mut fur = [hair(0.2, 0.8), hair(0.8, 0.2)];
        coat(fur.iter_mut(), &[(&skin, (2, 1, &[0, 0, 0, 255, 255, 255, 255, 255]))]);
        assert!(fur[0].colours.iter().all(|c| c[0] < 0.01) && fur[1].colours.iter().all(|c| (c[0] - 0.5).abs() < 0.01));
        // nothing to grow on: as it was
        coat(fur.iter_mut(), &[]);
        assert!((fur[1].colours[1][0] - 0.5).abs() < 0.01);
    }

    #[test]
    fn hair_that_swings_and_hair_that_keeps_still_are_read() {
        for (swings, third) in [(true, true), (true, false), (false, false)] {
            let d = file(swings, third);
            let s = strands(&d).unwrap();
            assert_eq!((s.guides, s.points, s.triangles.clone(), s.grown.clone()), (3, 4, vec![[0, 1, 2]], vec![[20, 40, 2]]));
            assert!((s.at[5][0] - 0.1).abs() < 1e-3 && (s.at[5][2] - 0.05).abs() < 1e-3);
            assert_eq!((s.bundles[1], s.bones.clone(), s.held[1].0[0]), (([10, 4], [0, 0, 255]), vec![7, 8], 1));
            assert!(strands(&d[..0x300]).is_none());
        }
        // a table of neither kind
        let mut d = file(false, false);
        d[0x200 + 4 * 21 + 1] ^= 1;
        assert!(strands(&d).is_none());
    }

    #[test]
    fn strands_become_ribbons_with_their_colour_on_their_bones() {
        let s = strands(&file(false, false)).unwrap();
        let mut dye = Dye::plain([1.0; 3]);
        dye.0[2] = [[0.0, 0.5, 0.0]; 9];
        let bone = |h: u32| (h == 8).then_some(3);
        let grown = grow("hairbob_mr1_000", &[s], None, &dye, Some(&Held { bone: &bone, head: 5 }), None, false).unwrap();
        assert_eq!((grown.guides.len(), grown.guides[1].len()), (3, 4));
        // 20 stand alone, the others are in two bundles between the guides and one around each
        assert_eq!((grown.hairs.iter().map(|h| h.bundle).max(), grown.hairs.iter().filter(|h| h.bundle == 0).count()), (Some(5), 20));
        let r = ribbons(&grown);
        let g = &r.geometries[0];
        // 20 single ones, 40 in two bundles and 10 around each guide, of three stretches with two triangles each
        let hairs = g.positions.len() / 8;
        assert!((88..=92).contains(&hairs), "{hairs}");
        assert_eq!((g.indices.len(), g.tints.len(), g.joints.len()), (hairs * 18, g.positions.len(), g.positions.len()));
        assert!(g.tints.iter().filter(|c| c[0] == 0.0 && c[1] > 0.0).count() > g.tints.len() * 9 / 10, "the third colour");
        assert!(g.joints.iter().any(|j| j[0] == 3) && g.joints.iter().any(|j| j[0] == 5) && g.weights.iter().all(|w| w[0] == 255));
        assert!(g.positions.iter().all(|p| p[0] > -0.01 && p[0] < 0.21 && p[2] > -0.01 && p[2] < 0.16));
    }

    #[test]
    fn hair_lies_under_a_hat() {
        // a plate half a meter wide, 10 cm over the middle of the head
        let plate = Geometry { positions: vec![[-0.25, -0.25, 0.1], [0.25, -0.25, 0.1], [0.25, 0.25, 0.1], [-0.25, 0.25, 0.1]], indices: vec![0, 1, 2, 0, 2, 3], ..Default::default() };
        let cap = Cap::of([&plate].into_iter(), [0.0; 3]).unwrap();
        assert!(cap.press(vec![[0.0, 0.01, 0.08], [0.0, 0.01, 0.15]]).is_none(), "all of it is covered");
        let line = cap.press(vec![[0.0, 0.01, 0.15], [0.0, 0.1, -0.1]]).unwrap();
        assert!(line[0][2] < 0.1 && line[1] == [0.0, 0.1, -0.1]);
        assert!(Cap::of(std::iter::empty(), [0.0; 3]).is_none());
    }

    #[test]
    fn dyes_are_ramps_by_the_joaat_of_their_name() {
        let hex = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
        let straight = hex(&[0.0, 0.0, 0.333, 0.333, 0.667, 0.667, 1.0, 1.0]);
        let colours = format!("<r><Item key=\"Red_1\"><Color0 x=\"float:0.0\" y=\"int:0\" z=\"int:0\"/><Color1 x=\"int:1\" y=\"int:0\" z=\"int:0\"/><Color2 x=\"int:1\" y=\"int:0\" z=\"int:0\"/><Color3 x=\"int:1\" y=\"int:1\" z=\"int:1\"/><ColorBezierPoints content=\"vector2_array\"><rbf-bytes>{straight}</rbf-bytes></ColorBezierPoints></Item></r>");
        let d = dyes(&colours, "<r><Item key=\"Red_1\"><Colors><Item>red_1</Item></Colors></Item></r>").unwrap();
        let one = &d[&nyxara_core::hash::joaat("red_1")];
        assert!(one.at(3, 0.0)[0] < 1e-3 && one.at(0, 0.5)[0] > 0.9 && one.at(0, 0.5)[1] < 1e-3);
        assert!(one.at(1, 1.0).iter().all(|v| *v > 0.99));
    }
}
