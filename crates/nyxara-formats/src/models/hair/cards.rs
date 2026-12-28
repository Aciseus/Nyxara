//! Hair as cards: a few hundred bent strips with a picture of many hairs on them, for games that cannot draw every hair.
//!
//! The hairs are first sorted into tufts. A tuft starts at the hair that is furthest from all others until there are as many as
//! the triangles allow; then each hair goes to the nearest one that it runs along with, and the middles of the tufts move to
//! where their hairs are. Hairs that lead another way never share a card, so a parting stays one. Each tuft becomes a strip along
//! its middle line, as wide as its hairs are apart, with a ridge so that it does not look flat from the side.
//!
//! The pictures are drawn here, not taken from the game, which has none. Each has four columns with fewer and fewer hairs, and a
//! strip gets the column that fits how thick its tuft is. The colours come from the hairs themselves, as colours of the corners.

use nyxara_core::error::Result;
use nyxara_formats::model::{Drawable, Geometry};
use nyxara_formats::models::hair::shape::{length, spread};
use nyxara_formats::models::hair::{cross, dot, drawn, sub, unit, Chance, Grown, Hair};
use nyxara_formats::picture::png_file;
use png::ColorType;

/// The points that hairs are compared at.
const STEPS: usize = 9;
type Middle = [[f32; 3]; STEPS];

const COLUMNS: usize = 4;
/// How many hairs each column of a picture has.
const HAIRS: [usize; COLUMNS] = [64, 42, 26, 14];

/// How a sort of hair is cut into cards.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    triangles: usize,
    /// How narrow and how wide a card may be, in metres.
    wide: [f32; 2],
    /// How many times wider than a real hair one on the picture is.
    thick: f32,
    /// The pixels of a side of the picture.
    picture: usize,
}

fn cut(name: &str) -> Cut {
    if name.contains("lashes") {
        Cut { triangles: 1200, wide: [0.0012, 0.004], thick: 2.4, picture: 512 }
    } else if name.contains("brows") {
        Cut { triangles: 1600, wide: [0.002, 0.007], thick: 1.6, picture: 512 }
    } else if ["beard", "mustache", "stubble"].iter().any(|word| name.contains(word)) {
        Cut { triangles: 4500, wide: [0.003, 0.014], thick: 1.2, picture: 1024 }
    } else {
        Cut { triangles: 9000, wide: [0.005, 0.026], thick: 1.0, picture: 1024 }
    }
}

/// The pictures of a sort of hair: brightness and holes, and the normals of its hairs. Each with a hash that no texture of the
/// game has.
pub fn pictures(name: &str) -> Result<[(u64, Vec<u8>); 2]> {
    let cut = cut(name);
    let (colours, normals) = paint(cut.picture, cut.thick);
    let hash = |what: &str| nyxara_core::hash::name64(&format!("nyxara/hair/{what}/{}/{}", cut.picture, cut.thick));
    let size = cut.picture as u32;
    Ok([(hash("cards"), png_file(size, size, ColorType::Rgba, &colours)?), (hash("normals"), png_file(size, size, ColorType::Rgba, &normals)?)])
}

/// Draws the hairs of the four columns from the root (above) to the tip.
fn paint(size: usize, thick: f32) -> (Vec<u8>, Vec<u8>) {
    let mut colours = [170, 170, 170, 0].repeat(size * size);
    let mut normals = [128, 128, 255, 255].repeat(size * size);
    let mut near = vec![-1f32; size * size];
    let mut luck = Chance(0x0C0A_57ED);
    let column = size as f32 / COLUMNS as f32;
    for (number, &hairs) in HAIRS.iter().enumerate() {
        for hair in 0..hairs {
            // evenly across, moved a little, with free room on both sides for the smaller versions of the picture
            let place = 0.08 + 0.84 * (hair as f32 + luck.next()) / hairs as f32;
            let (sway, turn, often) = (0.05 * (luck.next() - 0.5), luck.next() * std::f32::consts::TAU, 1.0 + 2.0 * luck.next());
            // hairs meet a little towards the tip, and end at many heights, so that a card has no edge there
            let (end, meets) = (0.42 + 0.58 * luck.next().powf(0.7), 0.12 + 0.2 * luck.next());
            let (half, light, depth) = ((0.9 + 0.9 * luck.next()) * thick * size as f32 / 1024.0, 0.55 + 0.45 * luck.next(), luck.next());
            for row in 0..(end * size as f32) as usize {
                let along = row as f32 / size as f32;
                let middle = place + (0.5 - place) * meets * along + sway * ((along * often * 3.0 + turn).sin() - turn.sin()) * along;
                let middle = (number as f32 + middle.clamp(0.03, 0.97)) * column;
                let left = 1.0 - (along / end).powi(3);
                let half = (half * (0.35 + 0.65 * left)).max(0.55);
                let (from, to) = ((middle - half - 1.0).max(number as f32 * column) as usize, ((middle + half + 1.0) as usize).min(((number + 1) as f32 * column) as usize - 1));
                for x in from..=to {
                    let off = (x as f32 + 0.5 - middle) / half;
                    let cover = ((1.0 - off.abs()) * half + 0.5).clamp(0.0, 1.0) * left.sqrt();
                    let at = row * size + x;
                    let alpha = (cover * 255.0) as u8;
                    // the hair in front is the one that is seen; behind it there is still hair
                    if cover > 0.3 && depth > near[at] {
                        near[at] = depth;
                        let shade = (light * (0.72 + 0.28 * depth) * (0.8 + 0.2 * along) * 255.0) as u8;
                        colours[4 * at..4 * at + 3].fill(shade);
                        let across = off.clamp(-0.9, 0.9);
                        normals[4 * at] = ((across + 1.0) * 127.5) as u8;
                        normals[4 * at + 2] = (((1.0 - across * across).sqrt() + 1.0) * 127.5) as u8;
                    }
                    colours[4 * at + 3] = colours[4 * at + 3].max(alpha);
                }
            }
        }
    }
    (colours, normals)
}

/// How far apart two hairs are: at their roots, and on their way.
fn apart(a: &Middle, b: &Middle) -> f32 {
    let far = |step: usize| { let d = sub(a[step], b[step]); dot(d, d) };
    far(0) + 0.6 * far(STEPS / 2) + 0.25 * far(STEPS - 1)
}

/// Whether two hairs run along with each other.
fn together(a: &Middle, b: &Middle) -> bool {
    let way = |line: &Middle| unit(sub(line[STEPS / 2], line[0]));
    dot(way(a), way(b)) > 0.55
}

/// The tuft that each hair is in, and their middles.
fn tufts(lines: &[Middle], many: usize) -> (Vec<usize>, Vec<Middle>) {
    // so many hairs say as much about where tufts should be as all of them
    let some: Vec<&Middle> = lines.iter().step_by(lines.len().div_ceil(6000)).collect();
    let mut middles = vec![*some[0]];
    let mut far: Vec<f32> = vec![f32::INFINITY; some.len()];
    while middles.len() < many.min(some.len()) {
        let last = middles[middles.len() - 1];
        for (line, far) in some.iter().zip(&mut far) {
            // one that runs another way is as good as one that is 5 cm further away
            *far = far.min(apart(line, &last) + if together(line, &last) { 0.0 } else { 0.0025 });
        }
        let Some((next, most)) = far.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else { break };
        if *most < 1e-9 { break; }
        middles.push(*some[next]);
    }
    let nearest = |line: &Middle, middles: &[Middle]| -> usize {
        let key = |middle: &Middle| (!together(line, middle), apart(line, middle));
        (0..middles.len()).min_by(|a, b| { let (a, b) = (key(&middles[*a]), key(&middles[*b])); a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)) }).unwrap_or(0)
    };
    let mut own = Vec::new();
    for round in 0..3 {
        use rayon::prelude::*;
        own = lines.par_iter().map(|line| nearest(line, &middles)).collect();
        if round == 2 { break; }
        let mut sums = vec![([[0f32; 3]; STEPS], 0f32); middles.len()];
        for (line, tuft) in lines.iter().zip(&own) {
            let sum = &mut sums[*tuft];
            for step in 0..STEPS { for k in 0..3 { sum.0[step][k] += line[step][k]; } }
            sum.1 += 1.0;
        }
        for (middle, (sum, count)) in middles.iter_mut().zip(sums) {
            if count > 0.0 { *middle = sum.map(|point| point.map(|v| v / count)); }
        }
    }
    (own, middles)
}

/// How many pieces a card needs to follow its line: a straight one two, one that bends more.
fn pieces(line: &Middle) -> usize {
    let bend: f32 = line.windows(3).map(|three| dot(unit(sub(three[1], three[0])), unit(sub(three[2], three[1]))).clamp(-1.0, 1.0).acos()).sum();
    let long = length(line);
    let most = if long < 0.02 { 2 } else if long < 0.08 { 4 } else { STEPS - 1 };
    ((bend / 0.35).ceil() as usize + 1).clamp(2.min(most), most)
}

/// Makes cards of what has grown. `sheets` are the hashes that its two pictures are known by.
pub fn cards(grown: &Grown, sheets: [u64; 2]) -> Drawable {
    let cut = cut(&grown.name);
    let lines: Vec<Middle> = grown.hairs.iter().map(|hair| spread(&hair.line, STEPS, 1.0).try_into().unwrap_or([[0.0; 3]; STEPS])).collect();
    let mut g = Geometry { uvs: Some(Vec::new()), ..Default::default() };
    if !lines.is_empty() {
        // two quads side by side for each piece
        let usual = lines.iter().step_by(lines.len().div_ceil(200)).map(pieces).sum::<usize>() as f32 / lines.iter().step_by(lines.len().div_ceil(200)).count() as f32;
        let many = ((cut.triangles as f32 / (4.0 * usual)) as usize).clamp(1, lines.len());
        let (own, middles) = tufts(&lines, many);
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); middles.len()];
        for (hair, tuft) in own.iter().enumerate() { members[*tuft].push(hair); }
        members.retain(|members| !members.is_empty());
        let usual = lines.len() as f32 / members.len() as f32;
        // the largest first, so that small ones go if there are too many after all
        members.sort_by_key(|members| std::cmp::Reverse(members.len()));
        for (number, members) in members.iter().enumerate() {
            card(&mut g, number, members, &lines, &grown.hairs, grown.middle, &cut, usual);
            if g.indices.len() / 3 >= cut.triangles || g.positions.len() > 65_000 { break; }
        }
    }
    let mut made = drawn(&grown.name, g);
    (made.diffuse, made.bump, made.clear) = (vec![Some(sheets[0])], vec![Some(sheets[1])], vec![1]);
    made
}

#[allow(clippy::too_many_arguments)]
fn card(g: &mut Geometry, number: usize, members: &[usize], lines: &[Middle], hairs: &[Hair], head: [f32; 3], cut: &Cut, usual: f32) {
    let count = members.len() as f32;
    let middle: Middle = std::array::from_fn(|step| [0, 1, 2].map(|k| members.iter().map(|hair| lines[*hair][step][k]).sum::<f32>() / count));
    let pieces = pieces(&middle);
    let mut line = spread(&middle, pieces + 1, 1.0);
    // its hairs have many lengths, and it is as long as the long ones
    let mut lengths: Vec<f32> = members.iter().map(|hair| length(&lines[*hair])).collect();
    lengths.sort_by(f32::total_cmp);
    let (own, longest) = (length(&line), lengths[(lengths.len() - 1) * 9 / 10]);
    if own > 1e-6 {
        let more = (longest / own - 1.0).clamp(0.0, 0.6);
        let last = sub(line[pieces], line[pieces - 1]);
        line[pieces] = [0, 1, 2].map(|k| line[pieces][k] + last[k] * more * pieces as f32);
        line = spread(&line, pieces + 1, 1.0);
    }
    // whose bones it follows: those of the hair nearest to its middle
    let first = members.iter().min_by(|a, b| apart(&lines[**a], &middle).total_cmp(&apart(&lines[**b], &middle))).copied().unwrap_or(0);
    let full = count / usual;
    let column = if full > 1.3 { 0 } else if full > 0.8 { 1 } else if full > 0.4 { 2 } else { 3 };
    let start = g.positions.len() as u32;
    let mut before: Option<[f32; 3]> = None;
    for (piece, p) in line.iter().enumerate() {
        let along = unit(sub(line[(piece + 1).min(pieces)], line[piece.saturating_sub(1)]));
        let mut side = cross(along, unit(sub(*p, head)));
        // hair that stands straight up has no side of its own
        if dot(side, side) < 1e-4 { side = before.unwrap_or_else(|| cross(along, [0.36, 0.48, 0.8])); }
        let mut side = unit(side);
        if before.is_some_and(|before| dot(before, side) < 0.0) { side = side.map(|v| -v); }
        before = Some(side);
        let up = unit(cross(side, along));
        let t = piece as f32 / pieces as f32;
        let step = (t * (STEPS - 1) as f32).round() as usize;
        let (mut wide, mut colour) = (0.0, [0f32; 3]);
        for hair in members {
            let off = dot(sub(lines[*hair][step], middle[step]), side);
            wide += off * off;
            let own = &hairs[*hair].colours;
            let own = own.get((t * (own.len().max(1) - 1) as f32).round() as usize).copied().unwrap_or_default();
            for k in 0..3 { colour[k] += own[k] / count; }
        }
        let half = (1.9 * (wide / count).sqrt()).clamp(cut.wide[0] / 2.0, cut.wide[1] / 2.0);
        for (across, u) in [(-1.0f32, 0.0f32), (0.0, 0.5), (1.0, 1.0)] {
            let ridge = 0.22 * half * (1.0 - across.abs());
            g.positions.push([0, 1, 2].map(|k| p[k] + side[k] * half * across + up[k] * ridge));
            g.normals.push(unit([0, 1, 2].map(|k| up[k] + side[k] * across * 0.55)));
            // every other card has its picture the other way round
            let u = if number % 2 == 0 { u } else { 1.0 - u };
            if let Some(uvs) = &mut g.uvs { uvs.push([(column as f32 + 0.04 + 0.92 * u) / COLUMNS as f32, 0.004 + 0.99 * t]); }
            // the picture is not white
            g.tints.push(colour.map(|v| (v * 1.5).min(1.0)));
            if let Some((joints, weights)) = hairs[first].follows {
                g.joints.push(joints);
                g.weights.push(weights);
            }
        }
        if piece > 0 {
            let b = start + 3 * (piece as u32 - 1);
            for left in [b, b + 1] { g.indices.extend([left, left + 1, left + 3, left + 3, left + 1, left + 4]); }
        }
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::hair::cards::*;

    /// A head of hair that is parted in the middle: 3000 hairs that fall to both sides.
    fn parted() -> Grown {
        let mut luck = Chance(41);
        let hairs = (0..3000).map(|number| {
            let side = if number % 2 == 0 { 1.0 } else { -1.0 };
            let (x, y) = (side * (0.004 + 0.05 * luck.next()), 0.16 * (luck.next() - 0.5));
            let line = (0..8).map(|i| { let t = i as f32 / 7.0; [x + side * 0.07 * (1.0 - (1.0 - t).powi(2)), y, 1.7 + 0.02 * t - 0.2 * t * t] }).collect::<Vec<_>>();
            Hair { colours: vec![[if side > 0.0 { 0.5 } else { 0.1 }, 0.1, 0.1]; 8], widths: vec![0.0004; 8], line, follows: Some(([4, 0, 0, 0, 0, 0, 0, 0], [255, 0, 0, 0, 0, 0, 0, 0])), ..Default::default() }
        }).collect();
        Grown { name: "hairbob_fr1_000".into(), hairs, guides: Vec::new(), middle: [0.0, 0.0, 1.6] }
    }

    #[test]
    fn a_head_becomes_few_cards_and_keeps_its_parting() {
        let grown = parted();
        let made = cards(&grown, [1, 2]);
        let g = &made.geometries[0];
        let triangles = g.indices.len() / 3;
        assert!((3000..=9040).contains(&triangles), "{triangles}");
        assert_eq!((g.normals.len(), g.uvs.as_ref().unwrap().len(), g.tints.len(), g.joints.len()), (g.positions.len(), g.positions.len(), g.positions.len(), g.positions.len()));
        assert!(g.indices.iter().all(|i| (*i as usize) < g.positions.len()) && g.positions.iter().flatten().all(|v| v.is_finite()));
        // no card has hairs of both sides, so none has a colour between theirs
        let reds: Vec<f32> = g.tints.iter().map(|tint| tint[0]).collect();
        assert!(reds.iter().all(|red| (red - 0.75).abs() < 1e-3 || (red - 0.15).abs() < 1e-3), "{:?}", reds.iter().find(|red| (0.2..0.7).contains(*red)));
        // it covers the head like the hairs do
        let ends = |points: &mut dyn Iterator<Item = [f32; 3]>| points.fold((f32::MAX, f32::MIN), |ends, p| (ends.0.min(p[0]), ends.1.max(p[0])));
        let (own, all) = (ends(&mut g.positions.iter().copied()), ends(&mut grown.hairs.iter().flat_map(|hair| hair.line.iter().copied())));
        assert!((own.0 - all.0).abs() < 0.02 && (own.1 - all.1).abs() < 0.02, "{own:?} {all:?}");
        assert_eq!((made.diffuse, made.bump, made.clear), (vec![Some(1)], vec![Some(2)], vec![1]));
    }

    #[test]
    fn one_hair_is_one_card() {
        let one = Grown { hairs: vec![Hair { line: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.01]], colours: vec![[0.2; 3]; 2], ..Default::default() }], name: "eyelashes".into(), guides: Vec::new(), middle: [0.0, 0.0, -0.1] };
        let g = &cards(&one, [0, 0]).geometries[0];
        assert_eq!((g.positions.len(), g.indices.len()), (9, 24));
        assert!(g.positions.iter().flatten().chain(g.normals.iter().flatten()).all(|v| v.is_finite()) && g.joints.is_empty());
    }

    #[test]
    fn the_picture_has_hairs_and_holes() {
        let [(cards, colours), (normals, _)] = pictures("hairbob").unwrap();
        assert!(cards != normals && pictures("hairlong").unwrap()[0].0 == cards && pictures("eyelashes").unwrap()[0].0 != cards);
        let picture = nyxara_formats::picture::Picture::read(&colours).unwrap();
        let solid = |column: usize, rows: std::ops::Range<usize>| {
            let all: Vec<bool> = rows.flat_map(|y| (column * 256..(column + 1) * 256).map(move |x| (x, y))).map(|(x, y)| picture.bytes[4 * (y * 1024 + x) + 3] > 127).collect();
            all.iter().filter(|solid| **solid).count() as f32 / all.len() as f32
        };
        let full: Vec<f32> = (0..4).map(|column| solid(column, 100..300)).collect();
        assert!(full.windows(2).all(|two| two[0] > two[1]) && full[0] > 0.45 && full[3] < 0.3 && full[3] > 0.08, "{full:?}");
        // it gets thinner towards the tips, and the edges of the columns stay free
        assert!((0..4).all(|column| solid(column, 980..1020) < 0.5 * solid(column, 100..300)));
        assert!((0..1024).all(|y| (0..4).all(|column| picture.bytes[4 * (y * 1024 + column * 256) + 3] == 0)));
    }
}
