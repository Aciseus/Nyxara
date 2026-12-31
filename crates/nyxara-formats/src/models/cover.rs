//! What a body wears, seen from the skin. The game hides the skin that lies under clothes; without that it comes through
//! them. Its kits say what: each vertex has the number of a region, and a garment has a set of regions for every layer under
//! it that one does not see (`leave_out`). For parts without that, this finds the covered skin by its place (`hide`). It also
//! sees to it that nobody stands there with nothing on.

use nyxara_formats::model::Drawable;
use std::collections::HashMap;

const TOPS: &[&str] = &["shirt", "tshirt", "tanktop", "sweatshirt", "sweater", "hoodie", "basetops", "bodice", "vest", "bra"];
const BOTTOMS: &[&str] = &["pants", "shorts", "skirt", "basebottomssports", "undies"];
const WHOLE: &[&str] = &["dress", "fullbody", "swimsuit", "bodysuit", "lingerie", "costume", "coverall", "jumpsuit", "robe", "gown", "uniform"];

/// The kind of thing a part is: its first word, after the name of the character it was made for.
fn is(name: &str, starts: &[&str]) -> bool {
    name.split('_').any(|w| starts.iter().any(|s| w.starts_with(s)) && w != "shirtless" && !w.starts_with("bracelet"))
}

/// How far out a part is worn, and what hides it: only what is worn further out than the second number. Trousers are hidden
/// by nothing (a shirt may be in them), a head only by masks and wraps, and shoes only by the legs of trousers (`hems`).
fn layer(name: &str) -> Option<(u8, u8)> {
    const NEVER: u8 = 9;
    if is_skin(name) {
        return Some((0, 0));
    }
    if name.contains("head_") && !name.contains("_eyes") && !name.starts_with("mannequin") {
        return Some((0, 7));
    }
    [
        (&["wrap", "masks"][..], (8, NEVER)),
        (&["jacket", "coat", "gilet", "armortorso"], (6, NEVER)),
        (&["undies", "basebottoms", "basetops", "socks", "tights", "brabikini", "bralette", "brasports"], (1, 1)),
        (&["hoodie", "sweater", "sweatshirt", "vest"], (4, 4)),
        (&["shirt"], (3, 3)),
        (BOTTOMS, (2, NEVER)),
        (TOPS, (2, 2)),
        (WHOLE, (2, 2)),
        (&["shoes", "boots"], (1, NEVER)),
        (&["gloves"], (1, 1)),
    ].iter().find(|l| is(name, l.0)).map(|l| l.1)
}

/// Where the legs of trousers end, around each foot: twelve directions from the middle of what the foot wears.
struct Hem {
    left: bool,
    middle: [f32; 2],
    low: [f32; 12],
}

impl Hem {
    fn side(&self, p: V) -> usize {
        (((p[1] - self.middle[1]).atan2(p[0] - self.middle[0]) / std::f32::consts::TAU + 0.5) * 12.0) as usize % 12
    }

    /// Whether a place on a shoe is in the leg.
    fn covers(&self, p: V) -> bool {
        (p[0] < 0.0) == self.left && p[2] > self.low[self.side(p)] + 0.01
    }
}

/// The hems of the trousers in `all` over a shoe or boot; none when they are tucked into it, or end above it.
fn hems(all: &[Drawable], shoe: &Drawable) -> Vec<Hem> {
    let legs = |d: &&Drawable| (is(&d.name, &["pants", "fullbody", "coverall", "jumpsuit"])) && !d.name.contains("tuck");
    [true, false].into_iter().filter_map(|left| {
        let on = |p: &&V| (p[0] < 0.0) == left;
        let of = |d: &Drawable| d.geometries.iter().flat_map(|g| &g.positions).copied().collect::<Vec<V>>();
        let shoe: Vec<V> = of(shoe).iter().filter(on).copied().collect();
        let top = shoe.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        // the upper part of it is around the ankle
        let bottom = shoe.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        let ankle: Vec<&V> = shoe.iter().filter(|p| p[2] > bottom + (top - bottom) * 0.6).collect();
        let n = ankle.len().max(1) as f32;
        let mut hem = Hem { left, middle: [0, 1].map(|k| ankle.iter().map(|p| p[k]).sum::<f32>() / n), low: [f32::MAX; 12] };
        for p in all.iter().filter(legs).flat_map(of).filter(|p| (p[0] < 0.0) == left && p[2] < top + 0.1) {
            let s = hem.side(p);
            hem.low[s] = hem.low[s].min(p[2]);
        }
        // a direction without a vertex of the hem has its neighbour's
        let low = hem.low;
        for s in 0..12 {
            if low[s] == f32::MAX {
                hem.low[s] = low[(s + 1) % 12].min(low[(s + 11) % 12]);
            }
        }
        (hem.low.iter().filter(|v| **v < top).count() > 6).then_some(hem)
    }).collect()
}

fn is_skin(name: &str) -> bool {
    name.split('_').any(|w| w == "hand" || w == "feet")
}

/// The cut of a body (fr1, mb1…), from its bare hands or feet.
fn cut(names: &[&str]) -> Option<String> {
    names.iter().filter(|n| is_skin(n)).find_map(|n| n.split('_').find(|w| w.len() >= 3 && w.ends_with('1') && w.starts_with(['m', 'f'])).map(str::to_string))
}

/// What a body lacks to be dressed: the names of plain clothes, the first of each list that the game has. `None` for a
/// body there are no plain clothes for: it is left out.
pub fn plain_clothes(names: &[&str]) -> Option<Vec<&'static [&'static str]>> {
    let Some(cut) = cut(names) else { return Some(Vec::new()) };
    let whole = names.iter().any(|n| is(n, WHOLE));
    let (top, bottom) = (whole || names.iter().any(|n| is(n, TOPS)), whole || names.iter().any(|n| is(n, BOTTOMS)));
    let (shirt, shorts): (&'static [&'static str], &'static [&'static str]) = match cut.as_str() {
        "fr1" | "fb1" => (&["tanktopsports_fr1_000_slim_un_full", "basetopstights_fr1_002_compression_cc_un_non_full", "tshirtcrewneck_fr1_001_slim_cc_un_short_full"], &["basebottomssports_fr1_001_compression_hw_high_full", "shortshotpants_fr1_000_compression_hw_high_full"]),
        "mr1" | "mb1" => (&["tanktopcasual_mr1_000_slim_un_full"], &["shortsboard_mr1_000_regular_lw_long_full", "shortscargo_mr1_001_regular_mw_long_full"]),
        _ => return (top && bottom).then(Vec::new),
    };
    let mut add = Vec::new();
    if !top && cut.starts_with('f') {
        add.push(shirt);
    }
    if !bottom {
        add.push(shorts);
    }
    Some(add)
}

type V = [f32; 3];
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Whether the way from `p` along `d` meets the triangle before its end.
fn meets(p: V, d: V, t: &[V; 3]) -> bool {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-12 {
        return false;
    }
    let (s, f) = (sub(p, t[0]), 1.0 / a);
    let u = f * dot(s, h);
    let q = cross(s, e1);
    let v = f * dot(d, q);
    let w = f * dot(e2, q);
    u >= -0.02 && v >= -0.02 && u + v <= 1.02 && (0.0..=1.0).contains(&w)
}

const CELL: f32 = 0.03;
/// How far under and over the skin its clothes are looked for, in metres.
const UNDER: f32 = 0.02;
const OVER: f32 = 0.06;
/// How far something reaches under clothes before it counts as deep under them, and how near to a covered place one is covered
/// as well: the edge of a waistband looks up, and its inside looks at the skin.
const DEEP: f32 = 0.045;
const BESIDE: f32 = 0.015;
/// How far under a shirt the jacket is looked for that it stands out of.
const LOOSE: f32 = 0.09;

/// A set of regions: number 1 is the lowest bit of the first byte. 0 is no region.
pub type Regions = [u8; 32];

fn has(set: &Regions, region: u8) -> bool {
    region > 0 && set[(region as usize - 1) / 8] >> ((region - 1) % 8) & 1 == 1
}

/// The layer by which a part hides regions of itself, the second number of its vertices.
const SELF: u32 = 0x2758_22C4;

/// What the kit says of a drawable: the part it belongs to, the layer of its regions, and the regions of layers it hides.
#[derive(Clone, Copy)]
pub struct Worn<'a> {
    pub part: usize,
    pub layer: u32,
    pub hides: &'a [(u32, Regions)],
}

/// Leaves out what the kits say is not seen. Returns for each drawable whether that is all there is to it: so it is with skin.
/// Loose clothes can stand out of those over them in places that no kit names.
pub fn leave_out(all: &mut [Drawable], worn: &[Worn]) -> Vec<bool> {
    let heights = |d: &Drawable| d.geometries.iter().flat_map(|g| &g.positions).map(|p| p[2]).fold(f32::MIN, f32::max);
    // a shoe hides of trousers what is in it, and nothing above its shaft
    let tops: Vec<Option<f32>> = all.iter().map(|d| is(&d.name, &["shoes", "boots"]).then(|| heights(d))).collect();
    all.iter_mut().zip(worn).map(|(d, own)| {
        let bare = is_skin(&d.name);
        let over: Vec<(&Regions, f32)> = worn.iter().zip(&tops).filter(|(w, _)| w.part != own.part && own.layer != 0)
            .flat_map(|(w, top)| w.hides.iter().filter(|h| h.0 == own.layer).map(move |h| (&h.1, top.filter(|_| !bare).unwrap_or(f32::MAX)))).collect();
        let itself: Vec<&Regions> = own.hides.iter().filter(|h| h.0 == SELF).map(|h| &h.1).collect();
        let told = own.layer != 0 && layer(&d.name).is_some_and(|l| l.0 == 0) && d.geometries.iter().any(|g| !g.regions.is_empty());
        for g in d.geometries.iter_mut().filter(|g| g.regions.len() == g.positions.len()) {
            let gone: Vec<bool> = g.regions.iter().zip(&g.positions).map(|(r, p)| over.iter().any(|(set, top)| p[2] <= *top && has(set, r[0])) || itself.iter().any(|set| has(set, r[1]))).collect();
            g.indices = g.indices.chunks_exact(3).filter(|t| !t.iter().all(|&i| gone.get(i as usize) == Some(&true))).flatten().copied().collect();
        }
        d.geometries.retain(|g| !g.indices.is_empty());
        told
    }).collect()
}

/// The clothes that hide what is under them: their triangles, each with how far out it is worn and the way its outside looks,
/// and which of them are near a place.
struct Cloth {
    triangles: Vec<([V; 3], u8, V)>,
    near: HashMap<[i32; 3], Vec<u32>>,
}

impl Cloth {
    fn of<'a>(all: impl IntoIterator<Item = &'a Drawable>) -> Cloth {
        // nothing is hidden under what one can see through
        let clear = |d: &Drawable| ["fishnet", "mesh", "lace", "sheer", "tights_", "stocking"].iter().any(|w| d.name.contains(w)) || d.clear.iter().any(|&c| c == 2);
        let mut triangles: Vec<([V; 3], u8, V)> = Vec::new();
        for d in all.into_iter().filter(|d| !clear(d)) {
            let Some(own) = layer(&d.name).map(|l| l.0).filter(|&l| l > 0) else { continue };
            for g in &d.geometries {
                let looks = |t: &[u32]| t.iter().filter_map(|&i| g.normals.get(i as usize)).fold([0.0; 3], |a, n| [0, 1, 2].map(|k| a[k] + n[k]));
                triangles.extend(g.indices.chunks_exact(3).filter_map(|t| Some(([*g.positions.get(t[0] as usize)?, *g.positions.get(t[1] as usize)?, *g.positions.get(t[2] as usize)?], own, looks(t)))));
            }
        }
        let mut near: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, (t, ..)) in triangles.iter().enumerate() {
            let (lo, hi) = ([0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k])), [0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k])));
            let (a, b) = (cell(lo), cell(hi));
            if (0..3).any(|k| b[k] - a[k] > 40) {
                continue;
            }
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        near.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        Cloth { triangles, near }
    }

    /// Whether there is any between `from` and the end of `way` that is worn further out than `own`; if it is to be `over` that
    /// place, one that the way leads out of: not a shirt that the inside of a waistband looks at.
    fn on(&self, from: V, way: V, own: u8, over: bool) -> bool {
        let mut last = [i32::MIN; 3];
        (0..=10).any(|i| {
            let c = cell([0, 1, 2].map(|k| from[k] + way[k] * i as f32 / 10.0));
            c != std::mem::replace(&mut last, c) && self.near.get(&c).is_some_and(|l| l.iter().map(|&t| &self.triangles[t as usize]).any(|t| t.1 > own && (!over || dot(t.2, way) > 0.0) && meets(from, way, &t.0)))
        })
    }
}

fn cell(v: V) -> [i32; 3] {
    v.map(|x| (x / CELL).floor() as i32)
}

/// Takes away the skin that lies under clothes, and the clothes under others, by their places. All parts are in the same
/// space, as they were modelled. What `told` is true for stays as it is.
pub fn hide(all: &mut [Drawable], told: &[bool]) {
    let free = |i: usize| told.get(i) != Some(&true);
    let cloth = Cloth::of(all.iter());
    let mut shoes: Vec<(V, V)> = Vec::new();
    for d in all.iter() {
        if is(&d.name, &["shoes", "boots"]) && !["sandal", "flipflop", "slipper", "court", "clog", "slider"].iter().any(|w| d.name.contains(w)) {
            for left in [true, false] {
                let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                for p in d.geometries.iter().flat_map(|g| &g.positions).filter(|p| (p[0] < 0.0) == left) {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                if lo[0] < hi[0] {
                    shoes.push((lo, hi));
                }
            }
        }
    }
    let shoes_in: Vec<(usize, Vec<Hem>)> = (0..all.len()).filter(|&i| free(i) && is(&all[i].name, &["shoes", "boots"])).map(|i| (i, hems(all, &all[i]))).collect();
    for (i, hems) in shoes_in.iter().filter(|x| !x.1.is_empty()) {
        for g in &mut all[*i].geometries {
            let hidden = |i: u32| g.positions.get(i as usize).is_some_and(|&p| hems.iter().any(|h| h.covers(p)));
            g.indices = g.indices.chunks_exact(3).filter(|t| !t.iter().all(|&i| hidden(i))).flatten().copied().collect();
        }
    }
    for (d, own) in all.iter_mut().enumerate().filter(|x| free(x.0)).filter_map(|(_, d)| layer(&d.name).map(|l| l.1).filter(|&l| l < 8).map(|l| (d, l))) {
        // what one wears has two sides and hangs loosely: it is hidden where it is well covered, and stays where it is
        let skin = matches!(own, 0 | 7);
        // a mask has holes for the eyes and the mouth, through which one sees far under it: a head stays whole there
        let head = own == 7;
        for g in &mut d.geometries {
            if g.normals.len() != g.positions.len() {
                continue;
            }
            let covered: Vec<bool> = g.positions.iter().zip(&g.normals).map(|(p, n)| {
                if is_skin(&d.name) && shoes.iter().any(|(lo, hi)| (p[0] < 0.0) == (lo[0] < 0.0) && p[2] < hi[2] - 0.015 && p[2] > lo[2] - 0.05 && p[0] > lo[0] - 0.03 && p[0] < hi[0] + 0.03) {
                    return true;
                }
                let under = if head { 0.004 } else if skin { UNDER } else { LOOSE };
                let (from, way) = ([0, 1, 2].map(|k| p[k] - n[k] * under), n.map(|v| v * (under + OVER)));
                cloth.on(from, way, own, false)
            }).collect();
            g.indices = g.indices.chunks_exact(3).filter(|t| head || !t.iter().all(|&i| covered.get(i as usize) == Some(&true))).flatten().copied().collect();
            // at an edge the skin goes in under the cloth
            for (i, _) in covered.iter().enumerate().filter(|x| *x.1) {
                (0..3).for_each(|k| g.positions[i][k] -= g.normals[i][k] * if head { 0.006 } else if skin { UNDER } else { UNDER / 2.0 });
            }
        }
        d.geometries.retain(|g| !g.indices.is_empty());
    }
}

/// Takes away what is deep under clothes, of the arms and the chest and of trousers. It cannot be seen there, but while a body
/// moves the cloth over it does not move quite the same way, and it would come through. What is near a hem, a collar or another
/// opening stays, so that one never sees where it ends. Legs stay whole: one sees far into the legs of shorts when somebody
/// sits. A shirt that is in the trousers is not over them.
pub fn bury(all: &mut [Drawable]) {
    let trousers = |d: &Drawable| is(&d.name, BOTTOMS);
    let (on_skin, on_trousers) = (Cloth::of(all.iter()), Cloth::of(all.iter().filter(|d| !trousers(d))));
    for d in all.iter_mut() {
        // shirts that are no further out than trousers hang over them all the same; shoes and what is worn under all do not
        // skin can touch the cloth, so it is looked for from a little below
        let (cloth, own, below) = if trousers(d) { (&on_trousers, 1, 0.0) } else if is(&d.name, &["hand"]) { (&on_skin, 0, 0.005) } else { continue };
        let places: Vec<V> = d.geometries.iter().flat_map(|g| g.positions.iter().copied()).collect();
        let looks: Vec<V> = d.geometries.iter().flat_map(|g| g.normals.iter().copied()).collect();
        if places.len() != looks.len() {
            continue;
        }
        let covered: Vec<bool> = places.iter().zip(&looks).map(|(p, n)| cloth.on([0, 1, 2].map(|k| p[k] - n[k] * below), n.map(|v| v * (OVER + below)), own, true)).collect();
        let under = Near::of(places.iter().zip(&covered).filter(|x| *x.1).map(|x| *x.0), BESIDE);
        let open = Near::of(places.iter().zip(&covered).filter(|(p, covered)| !**covered && !under.any(**p)).map(|x| *x.0), DEEP);
        let deep: Vec<bool> = places.iter().zip(&covered).map(|(p, covered)| *covered && !open.any(*p)).collect();
        let mut first = 0;
        for g in &mut d.geometries {
            let deep = &deep[first..][..g.positions.len()];
            first += g.positions.len();
            g.indices = g.indices.chunks_exact(3).filter(|t| !t.iter().all(|&i| deep.get(i as usize) == Some(&true))).flatten().copied().collect();
        }
        d.geometries.retain(|g| !g.indices.is_empty());
    }
}

/// Places in cells as wide as what counts as near.
struct Near(HashMap<[i32; 3], Vec<V>>, f32);

impl Near {
    fn of(places: impl Iterator<Item = V>, near: f32) -> Near {
        let mut cells: HashMap<[i32; 3], Vec<V>> = HashMap::new();
        for p in places {
            cells.entry(p.map(|v| (v / near).floor() as i32)).or_default().push(p);
        }
        Near(cells, near)
    }

    /// Whether one of them is near `p`.
    fn any(&self, p: V) -> bool {
        let [x, y, z] = p.map(|v| (v / self.1).floor() as i32);
        let is = |c: [i32; 3]| self.0.get(&c).is_some_and(|l| l.iter().any(|q| dot(sub(p, *q), sub(p, *q)) < self.1 * self.1));
        (-1..=1).any(|i| (-1..=1).any(|j| (-1..=1).any(|k| is([x + i, y + j, z + k]))))
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::model::Geometry;
    use nyxara_formats::models::cover::*;

    fn sheet(name: &str, y: f32, wide: f32) -> Drawable {
        let g = Geometry { positions: vec![[0.0, y, 0.0], [wide, y, 0.0], [0.0, y, wide], [1.0, y, 1.0], [1.1, y, 1.0], [1.0, y, 1.1]], uvs: None, normals: vec![[0.0, 1.0, 0.0]; 6], indices: vec![0, 1, 2, 3, 4, 5], shader: 0, joints: Vec::new(), weights: Vec::new(), ..Default::default() };
        Drawable { geometries: vec![g], diffuse: vec![None], bump: vec![None], shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: Vec::new(), bones: Vec::new(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn skin_under_clothes_is_taken_away() {
        let mut shirt = sheet("tshirtcrewneck_fr1_000", 0.01, 0.2);
        shirt.geometries[0].indices.truncate(3);
        let mut all = [sheet("hand_fr1_000_nude_cull", 0.0, 0.1), shirt];
        hide(&mut all, &[]);
        assert_eq!(all[0].geometries[0].indices, [3, 4, 5]);
        assert_eq!(all[1].geometries[0].indices.len(), 3);
    }

    #[test]
    fn clothes_hide_the_regions_their_kit_names() {
        let mut set = [0; 32];
        set[1] = 0b10; // number 10
        assert_eq!(SELF, nyxara_core::hash::joaat("self"));
        assert!(has(&set, 10) && !has(&set, 9) && !has(&set, 0) && !has(&set, 2));
        let of = |name: &str, regions: [[u8; 2]; 6]| { let mut d = sheet(name, 0.0, 0.1); d.geometries[0].regions = regions.to_vec(); d };
        let regions = [[10, 0], [10, 0], [10, 0], [10, 10], [3, 10], [3, 10]];
        let shirt = [(7, set)];
        let itself = [(SELF, set)];
        // the first triangle is under the shirt; one with a corner that is not stays
        let mut all = [of("hand_mr1_000", regions), of("shirt_mr1_000", [[0; 2]; 6]), of("hat_mr1", [[0; 2]; 6])];
        all[2].geometries[0].regions.clear();
        let told = leave_out(&mut all, &[Worn { part: 0, layer: 7, hides: &[] }, Worn { part: 1, layer: 8, hides: &shirt }, Worn { part: 2, layer: 0, hides: &[] }]);
        assert_eq!((told, &all[0].geometries[0].indices[..], all[1].geometries[0].indices.len()), (vec![true, false, false], &[3, 4, 5][..], 6));
        // what a part hides of a layer is for others, and what it hides of itself goes by the second number
        let mut all = [of("hand_mr1_000", regions)];
        leave_out(&mut all, &[Worn { part: 0, layer: 7, hides: &shirt }]);
        assert_eq!(all[0].geometries[0].indices.len(), 6);
        leave_out(&mut all, &[Worn { part: 0, layer: 7, hides: &itself }]);
        assert_eq!(all[0].geometries[0].indices, [0, 1, 2]);
        // a boot hides trousers up to its shaft only: the sheet's second triangle is a metre above it
        let mut boot = of("boots_mr1", [[0; 2]; 6]);
        boot.geometries[0].positions.iter_mut().for_each(|p| p[2] *= 0.3);
        let mut all = [of("pants_mr1", [[10, 0]; 6]), boot];
        leave_out(&mut all, &[Worn { part: 0, layer: 7, hides: &[] }, Worn { part: 1, layer: 0, hides: &shirt }]);
        assert_eq!(all[0].geometries[0].indices, [3, 4, 5]);
        // the kits' word stands: nothing is looked for by its place
        let mut all = [sheet("hand_mr1_000", 0.0, 0.1), sheet("tshirt_mr1", 0.01, 0.2)];
        hide(&mut all, &[true, false]);
        assert_eq!(all[0].geometries[0].indices.len(), 6);
    }

    /// A strip from 0 to `long`, its outside up or down.
    fn strip(name: &str, y: f32, long: f32, up: f32) -> Drawable {
        let count = (long / 0.01).round() as u32;
        let positions = (0..=count).flat_map(|i| [[i as f32 * 0.01, y, 0.0], [i as f32 * 0.01, y, 0.02]]).collect();
        let indices = (0..count).flat_map(|i| [2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 1, 2 * i + 3, 2 * i + 2]).collect();
        let g = Geometry { positions, normals: vec![[0.0, up, 0.0]; 2 * count as usize + 2], indices, ..Default::default() };
        Drawable { geometries: vec![g], name: name.into(), ..Default::default() }
    }

    #[test]
    fn what_is_deep_under_clothes_goes_and_what_is_near_a_hem_stays() {
        let left = |under: &str, over: Drawable| {
            let mut all = [strip(under, 0.0, 0.4, 1.0), over];
            bury(&mut all);
            assert_eq!(all[1].geometries[0].indices.len(), 6 * 25, "the clothes stay");
            all[0].geometries.first().map_or(0, |g| g.indices.len() / 6)
        };
        // of 40 pieces, 25 are under the shirt, and of these the last three are near its hem
        for (under, over) in [("hand_mr1_000_nude", "tshirtcrewneck_mr1"), ("shortscargo_mr1", "tshirtcrewneck_mr1"), ("pantsdress_mr1", "jacketsuit_mr1")] {
            let left = left(under, strip(over, 0.01, 0.25, 1.0));
            assert_eq!(left, 18, "{under}");
        }
        // legs stay whole, a shirt can be in the trousers, and the inside of a waistband looks at a shirt that is not over it
        assert_eq!(left("feet_mr1_000_nude", strip("shortscargo_mr1", 0.01, 0.25, 1.0)), 40);
        assert_eq!(left("pantsdress_mr1", strip("shirtcasual_mr1", -0.01, 0.25, 1.0)), 40);
        assert_eq!(left("shortscargo_mr1", strip("tshirtcrewneck_mr1", 0.01, 0.25, -1.0)), 40);
    }

    #[test]
    fn stockings_go_under_a_dress_and_a_shirt_under_a_jacket() {
        assert_eq!(["hand_fr1_000_nude", "basebottomstights_fr1_001", "undiesgstring_fr1", "tshirtcrewneck_mr1", "hoodiezip_mr1", "jacketsuit_mr1", "hatbucket_mr1", "cs_x_head_mr1_a", "cs_x_head_mr1_a_eyes", "wrapbalaclava_mr1"].map(|n| layer(n).map(|l| l.0)), [Some(0), Some(1), Some(1), Some(2), Some(4), Some(6), None, Some(0), None, Some(8)]);
        for (under, over) in [("basebottomstights_fr1_001_stockings", "dresscasual_fr1_000"), ("tshirtcrewneck_mr1_000", "jacketsuit_mr1_000")] {
            let mut top = sheet(over, 0.01, 0.2);
            top.geometries[0].indices.truncate(3);
            let mut all = [sheet(under, 0.0, 0.1), top];
            hide(&mut all, &[]);
            assert_eq!(all[0].geometries[0].indices, [3, 4, 5], "{under}");
            assert_eq!(all[1].geometries[0].indices.len(), 3);
        }
    }

    #[test]
    fn a_shirt_in_trousers_does_not_hide_them_and_a_collar_no_neck() {
        for (under, over) in [("pantsdress_mr1_001", "shirtcasual_mr1_000"), ("head_mr1_a", "shirtcasual_mr1_000")] {
            let mut all = [sheet(under, 0.0, 0.1), sheet(over, 0.01, 0.2)];
            hide(&mut all, &[]);
            assert_eq!(all[0].geometries[0].indices.len(), 6, "{under}");
        }
    }

    #[test]
    fn the_shaft_of_a_boot_is_in_the_leg_of_the_trousers() {
        // rings of eight around the left ankle: a boot from 0 to 30 cm, trousers down to 10 cm
        let tube = |name: &str, r: f32, heights: &[f32]| {
            let mut d = sheet(name, 0.0, 0.1);
            let g = &mut d.geometries[0];
            g.positions = heights.iter().flat_map(|&z| (0..24).map(move |i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; [-0.1 + r * a.cos(), r * a.sin(), z] })).collect();
            g.normals = Vec::new();
            g.indices = (0..heights.len() as u32 - 1).flat_map(|h| (0..24).flat_map(move |i| { let (a, b) = (h * 24 + i, h * 24 + (i + 1) % 24); [a, b, a + 24, a + 24, b, b + 24] })).collect();
            d
        };
        let mut all = [tube("bootswork_mr1_000", 0.05, &[0.0, 0.08, 0.2, 0.3]), tube("pantsdress_mr1_000", 0.04, &[0.1, 0.6])];
        hide(&mut all, &[]);
        assert_eq!((all[0].geometries[0].indices.len(), all[1].geometries[0].indices.len()), (2 * 24 * 6, 24 * 6));
        let mut all = [tube("bootswork_mr1_000", 0.05, &[0.0, 0.08, 0.2, 0.3]), tube("pantscargo_mr1_000_boottuckmid", 0.04, &[0.1, 0.6])];
        hide(&mut all, &[]);
        assert_eq!(all[0].geometries[0].indices.len(), 3 * 24 * 6);
    }

    #[test]
    fn a_head_stays_whole_under_a_mask() {
        let mut all = [sheet("head_fr1_a", 0.0, 0.1), sheet("masksbalaclava_fr1_000", 0.002, 0.2)];
        hide(&mut all, &[]);
        let g = &all[0].geometries[0];
        assert_eq!(g.indices.len(), 6);
        assert!((g.positions[0][1] + 0.006).abs() < 1e-6, "{:?}", g.positions[0]);
    }

    #[test]
    fn nobody_is_left_undressed() {
        let count = |l: &[&str]| plain_clothes(l).map(|x| x.len());
        assert_eq!(count(&["hand_fr1_000_nude_cull", "feet_fr1_000_nude_cull"]), Some(2));
        assert_eq!(count(&["hand_fr1_000_nude_cull", "shortsjeans_fr1_001"]), Some(1));
        assert_eq!(count(&["hand_fr1_000_nude_cull", "braceletchain_fr1_001", "pantsjeans_fr1_001"]), Some(1));
        assert_eq!(count(&["hand_mr1_000_nude_cull", "cs_x_pantsjeans_mr1_001"]), Some(0));
        assert_eq!(count(&["hand_fr1_000_nude_cull", "dresscasual_fr1_001"]), Some(0));
        assert_eq!(count(&["hand_mk1_000_nude_cull"]), None);
        assert_eq!(count(&["tail_dog"]), Some(0));
    }
}
