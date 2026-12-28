//! What covers the ground: grass, and the lines cars and people follow.
//!
//! Grass comes in batches in the map files (record 0x7C475B5D): one plant, a box, and up to thousands of places in it, each
//! 16 bits an axis (record 0xED86F522). Roads and pavements are graphs in archives of their own (`road_nodes.rpf`,
//! `pavement_nodes.rpf`), a file for each part of the map; a link names its two ends by file number and place in the file.

use nyxara_core::Ctx;
use nyxara_core::rpf::Archive;
use nyxara_formats::pso::Layout;
use rayon::prelude::*;
use std::collections::HashMap;

const BATCH: u32 = 0x7C47_5B5D;
const BLADE: u32 = 0xED86_F522;
const POSITION: u32 = 0x0C92_8991;

/// One plant of a map file, cut into squares of `STEP` metres: a piece's row in `grass.idx`, and its plants for `grass.bin`.
pub struct Piece {
    pub name: u32,
    pub path: u64,
    pub lo: [f32; 3],
    pub size: [f32; 3],
    /// How large the smallest and the largest are.
    pub scale: [f32; 2],
    pub reach: f32,
    pub mid: [f32; 2],
    /// 12 bytes a plant: place in the box (3 u16), the ground's direction (2 u8), colour (3 u8), size (u8).
    pub plants: Vec<[u8; 12]>,
}

pub const STEP: f32 = 32.0;

fn f(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4).map_or(0.0, |b| f32::from_le_bytes(b.try_into().unwrap()))
}
fn u(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

pub fn grass(d: &[u8], virt: usize) -> Vec<Piece> {
    let Ok(l) = Layout::open(d, virt) else { return Vec::new() };
    let find = || {
        let at = |n| l.place(BATCH, n);
        let blade = |n| l.place(BLADE, n);
        Some((at(0xA023_A02C)?, at(0x6ECE_BA6E)?, at(0xA066_4EE6)?, at(0xC015_6D12)?, at(0x1C08_0BB9)?, l.size(BLADE)?, blade(POSITION)?, blade(0xBB0B_13F0)?, blade(0x4E03_6667)?, blade(0x3CBA_3FE6)?))
    };
    let Some((name, hull, scale, reach, list, step, place, slope, colour, tall)) = find() else { return Vec::new() };
    let Some(top) = l.size(0xF377_E8C8).map(|s| s / 2) else { return Vec::new() };
    let mut out = Vec::new();
    for r in l.records(BATCH) {
        let lo: [f32; 3] = std::array::from_fn(|k| f(r, hull + 4 * k));
        let size: [f32; 3] = std::array::from_fn(|k| f(r, hull + top + 4 * k) - lo[k]);
        if !lo.iter().chain(&size).all(|v| v.is_finite() && v.abs() < 40_000.0) || size.iter().any(|v| *v < 0.0) {
            continue;
        }
        let mut cells: HashMap<(i32, i32), Vec<[u8; 12]>> = HashMap::new();
        for b in l.list(r, list, step).chunks_exact(step) {
            let (Some(p), Some(n), Some(c), Some(s)) = (b.get(place..place + 6), b.get(slope..slope + 2), b.get(colour..colour + 3), b.get(tall)) else { continue };
            let at = |k: usize| lo[k] + u16::from_le_bytes([p[2 * k], p[2 * k + 1]]) as f32 / 65535.0 * size[k];
            let mut row = [0u8; 12];
            row[..6].copy_from_slice(p);
            row[6..8].copy_from_slice(n);
            row[8..11].copy_from_slice(c);
            row[11] = *s;
            cells.entry(((at(0) / STEP).floor() as i32, (at(1) / STEP).floor() as i32)).or_default().push(row);
        }
        for ((x, y), mut plants) in cells {
            // in no order, so that a viewer that draws the first half has half of it everywhere
            plants.sort_by_cached_key(|p| p.iter().fold(0x811C_9DC5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193)));
            out.push(Piece { name: u(r, name), path: r.get(8..16).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap())), lo, size, scale: [f(r, scale), f(r, scale + 4)],
                reach: Some(f(r, reach)).filter(|v| *v > 0.0 && *v < 5000.0).unwrap_or(80.0), mid: [(x as f32 + 0.5) * STEP, (y as f32 + 0.5) * STEP], plants });
        }
    }
    out
}

/// A stretch of road: its ends, how wide it is, what it is (0 a road, 1 a way for people, 2 a way over water) and its lanes.
pub type Stretch = ([f32; 3], [f32; 3], f32, u8, u8);

struct Net {
    archive: &'static str,
    node: u32,
    link: u32,
    kind: u8,
    ends: [u32; 2],
}

const NETS: [Net; 2] = [
    Net { archive: "/road_nodes.rpf", node: 0xA2A1_07F9, link: 0x7177_E247, kind: 0, ends: [0xA022_7AD4, 0x8883_06FE] },
    Net { archive: "/pavement_nodes.rpf", node: 0x4521_0129, link: 0x0619_1E31, kind: 1, ends: [0xA022_7AD4, 0xE875_6D2A] },
];

pub fn roads(ctx: &Ctx, archives: &[Archive]) -> Vec<Stretch> {
    let mut out = Vec::new();
    for net in &NETS {
        type Read = (Vec<((u32, u32), [f32; 3])>, Vec<([(u32, u32); 2], f32, u8)>);
        let files: Vec<Read> = archives.iter().filter(|a| a.label.ends_with(net.archive)).flat_map(|a| a.entries.par_iter().filter_map(|e| {
            let d = a.read(&ctx.exe, e).ok()?;
            let l = Layout::any(&d, e.first as usize).ok()?;
            let (id, place) = (l.place(net.node, 0x65F1_B6A3)?, l.place(net.node, POSITION)?);
            let nodes = l.records(net.node).map(|r| ((u(r, id) & 0xFFFF, end(r, id)), std::array::from_fn(|k| f(r, place + 4 * k)))).collect();
            let links = l.place(net.link, net.ends[0]).zip(l.place(net.link, net.ends[1])).map(|(from, to)| {
                let (wide, lanes) = (l.place(net.link, 0x028E_A656), l.place(net.link, 0x5E32_3133).zip(l.place(net.link, 0xD851_53A7)));
                l.records(net.link).map(|r| ([(u(r, from) & 0xFFFF, end(r, from)), (u(r, to) & 0xFFFF, end(r, to))], wide.map_or(1.0, |w| f(r, w)),
                    lanes.map_or(0, |(a, b)| r.get(a).copied().unwrap_or(0) + r.get(b).copied().unwrap_or(0)))).collect()
            }).unwrap_or_default();
            Some((nodes, links))
        }).collect::<Vec<_>>()).collect();
        let nodes: HashMap<(u32, u32), [f32; 3]> = files.iter().flat_map(|x| x.0.iter().copied()).collect();
        let mut seen = std::collections::HashSet::new();
        for ([a, b], wide, lanes) in files.iter().flat_map(|x| &x.1) {
            // almost every link is there in both directions
            if !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            let (Some(p), Some(q)) = (nodes.get(a), nodes.get(b)) else { continue };
            if !p.iter().chain(q).all(|v| v.is_finite() && v.abs() < 40_000.0) {
                continue;
            }
            let boat = net.kind == 0 && [p, q].iter().all(|p| (p[2] - 0.3).abs() < 0.06);
            out.push((*p, *q, wide.clamp(0.5, 40.0), if boat { 2 } else { net.kind }, *lanes));
        }
    }
    out
}

/// The second number of a node's name: 16 bits after the first, in both graphs.
fn end(r: &[u8], at: usize) -> u32 {
    u(r, at) >> 16
}
