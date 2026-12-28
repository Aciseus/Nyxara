//! The whole map as one set of files that a viewer can read piece by piece: `nyxara --engine world <game> -o <folder>`.
//!
//! Where things stand comes from the game's map files (type 73, `.zmap`), what an archetype looks like from its type
//! files (type 74, `.ztyp`). Both carry their own schema (src/pso.rs). The places of the members of an entity, an
//! archetype and an instanced prop are those that Chomp by dhannyell documents (github.com/dhannyell/chomp, MIT or
//! Apache-2.0, crates/chomp-vfs/src/world_map.rs); every one is checked against the file's schema before it is used.
//!
//! What is written:
//! - `places.bin`: 52 bytes a placement: position (3 f32), rotation (4 i16, / 32767), scale across and up (2 f32), how far
//!   it is drawn and how near its parts replace it (2 f32), model, archetype, map file (3 u32), level, kind, 2 bytes free.
//!   They lie sorted by square, so one square is one run of bytes.
//! - `world.json`: the squares `[layer, x, y, first, count]`, each layer's square size and reach, the numbers of everything.
//! - `models.txt`, `maps.txt`: a line for each number: the path of the model or map file.
//! - `lights.bin`: 20 bytes a light: position (3 f32), colour (3 u8), a free byte, range (f32), by squares of 512 m.
//! - `sets.bin`, `interiors.json`: the interiors with their rooms and sets; what a set holds, as in `places.bin`.
//! - `points.bin`: 16 bytes for each thing that stands by itself: position (3 f32) and model. `words.json`: names by number.
//! - `grass.idx`, `grass.bin`: grass, see src/ground.rs. `roads.bin`: 32 bytes a stretch of road.
//! - `tiles.json`: navigation meshes by their number, and the collision files of every terrain tile.

use crate::{ground, pso::Layout};
use crate::Ctx;
use anyhow::{ensure, Context, Result};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use nyxara_core::{hash, rpf::{Archive, Entry}};

const MAP: u32 = 0xD359_3FA6;
pub const ENTITY: u32 = 0xCE50_1483;
const INTERIOR: u32 = 0x09CC_28BE;
const ARCHETYPE: u32 = 0x82D6_FC83;
const PROP: u32 = 0xBA04_9770;
/// The definition of an interior, its rooms and its sets (what a story or a shop's hours put there).
const INSIDE: u32 = 0x1050_6455;
const ROOM: u32 = 0x0B18_11F1;
const SET: u32 = 0xD6A7_99F9;
const NONE: u32 = u32::MAX;
/// Squares of these sizes hold what is drawn up to these distances; the last layer holds the rest.
const LAYERS: [(f32, f32); 4] = [(128.0, 160.0), (512.0, 700.0), (2048.0, 3000.0), (8192.0, f32::MAX)];

#[derive(Clone, Debug)]
pub struct Place {
    pub model: u64,
    pub name: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 2],
    pub reach: f32,
    pub near: f32,
    pub level: u8,
    /// 0 a placement, 1 an interior, 2 an instanced prop, 3 something in an interior.
    pub kind: u8,
}

fn u32_(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn u64_(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}
fn f32_(b: &[u8], o: usize) -> Option<f32> {
    Some(f32::from_bits(u32_(b, o)?)).filter(|v| v.is_finite())
}
fn f3(b: &[u8], o: usize) -> Option<[f32; 3]> {
    Some([f32_(b, o)?, f32_(b, o + 4)?, f32_(b, o + 8)?])
}
fn distance(l: &Layout, class: u32, r: &[u8], o: u32) -> f32 {
    if l.has(class, o, 0x21) { f32_(r, o as usize).filter(|d| *d > 0.0 && *d <= 50_000.0).unwrap_or(0.0) } else { 0.0 }
}

pub fn entity(l: &Layout, class: u32, r: &[u8]) -> Option<Place> {
    let inside = class == INTERIOR;
    if !(class == ENTITY || inside && l.has(class, 0x20, 0x4F)) || ![(0x10, 0x34), (0x38, 0x32), (0x44, 0x4A), (0x54, 0x21), (0x58, 0x21), (0x7E, 0x60)].iter().all(|&(o, t)| l.has(class, o, t)) {
        return None;
    }
    let q = [f32_(r, 0x10)?, f32_(r, 0x14)?, f32_(r, 0x18)?, f32_(r, 0x1C)?];
    let p = Place {
        model: u64_(r, if inside { 0x20 } else { 0x08 })?,
        name: u32_(r, 0x44)?,
        pos: f3(r, 0x38)?,
        // an entity's rotation is stored turned the other way, an interior's as it is
        rot: if inside { q } else { [-q[0], -q[1], -q[2], q[3]] },
        scale: [f32_(r, 0x54)?, f32_(r, 0x58)?],
        reach: distance(l, class, r, 0x60),
        near: distance(l, class, r, 0x64),
        level: *r.get(0x7E)?,
        kind: inside as u8,
    };
    let unit = p.rot.iter().map(|v| v * v).sum::<f32>();
    ((unit - 1.0).abs() < 0.01 && p.scale.iter().all(|s| (0.001..=100.0).contains(s))).then_some(p)
}

/// The rotation (x, y, z, w) of a matrix given as its three columns, each of length 1.
fn quaternion(m: [[f32; 3]; 3]) -> [f32; 4] {
    let t = m[0][0] + m[1][1] + m[2][2];
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [(m[1][2] - m[2][1]) / s, (m[2][0] - m[0][2]) / s, (m[0][1] - m[1][0]) / s, s / 4.0]
    } else {
        let i = if m[0][0] > m[1][1] && m[0][0] > m[2][2] { 0 } else if m[1][1] > m[2][2] { 1 } else { 2 };
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let s = (1.0 + m[i][i] - m[j][j] - m[k][k]).max(0.0).sqrt() * 2.0;
        let mut q = [0.0; 4];
        q[i] = s / 4.0;
        q[j] = (m[i][j] + m[j][i]) / s;
        q[k] = (m[i][k] + m[k][i]) / s;
        q[3] = (m[j][k] - m[k][j]) / s;
        q
    };
    let n = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    q.map(|v| v / n)
}

/// One instanced prop: three rows of four floats.
fn prop(item: &[u8]) -> Option<([f32; 3], [f32; 4], [f32; 2])> {
    let (a, b, c) = (f3(item, 0)?, f3(item, 16)?, f3(item, 32)?);
    let pos = [f32_(item, 12)?, f32_(item, 28)?, f32_(item, 44)?];
    let mut m: [[f32; 3]; 3] = std::array::from_fn(|k| [a[k], b[k], c[k]]);
    let len = m.map(|v| v.iter().map(|x| x * x).sum::<f32>().sqrt());
    if !len.iter().all(|s| (0.001..=100.0).contains(s)) {
        return None;
    }
    for (v, n) in m.iter_mut().zip(len) {
        v.iter_mut().for_each(|x| *x /= n);
    }
    Some((pos, quaternion(m), [len[0], len[2]]))
}

/// What a map file places.
pub fn read(d: &[u8], virt: usize) -> Result<Vec<Place>> {
    let l = Layout::open(d, virt)?;
    let mut out = Vec::new();
    let Some((MAP, root)) = l.root() else { return Ok(out) };
    if l.has(MAP, 0xD0, 0x52) {
        if let Some((_, refs)) = l.array(root, 0xD0, 8) {
            out.extend(refs.chunks_exact(8).filter_map(|p| l.resolve(u64_(p, 0)?).and_then(|(c, r)| entity(&l, c, r))));
        }
    }
    // instanced props: two lists of 368-byte records, in place or by reference
    if let Some(batches) = l.size(PROP).filter(|&s| s == 368).and(root.get(0x140..)) {
        for slot in [8, 0x18] {
            let records: Vec<&[u8]> = match l.array(batches, slot, 368) {
                Some((PROP, r)) => r.chunks_exact(368).collect(),
                _ => l.array(batches, slot, 8).map(|(_, r)| r.chunks_exact(8).filter_map(|p| l.resolve(u64_(p, 0)?).filter(|x| x.0 == PROP)?.1.get(..368)).collect()).unwrap_or_default(),
            };
            for r in records {
                let (Some(name), Some((_, items))) = (u32_(r, 0x44).filter(|n| *n != 0), l.array(r, 0x90, 64)) else { continue };
                let one = Place { model: u64_(r, 8).unwrap_or(0), name, pos: [0.0; 3], rot: [0.0; 4], scale: [1.0; 2], reach: distance(&l, PROP, r, 0x60), near: distance(&l, PROP, r, 0x64), level: 5, kind: 2 };
                out.extend(items.chunks_exact(64).filter_map(prop).map(|(pos, rot, scale)| Place { pos, rot, scale, ..one.clone() }));
            }
        }
    }
    out.retain(|p| p.pos.iter().all(|v| v.abs() < 40_000.0));
    Ok(out)
}

/// An archetype of a type file: its names, the drawable it uses (name and path hash), how far it is drawn.
pub struct Archetype {
    pub names: [u32; 2],
    pub asset: u32,
    pub path: u64,
    pub reach: f32,
}

pub fn archetypes(d: &[u8], virt: usize) -> Result<Vec<Archetype>> {
    let l = Layout::open(d, virt)?;
    if !l.size(ARCHETYPE).is_some_and(|s| (0x8C..=1024).contains(&s)) {
        return Ok(Vec::new());
    }
    let out = l.records(ARCHETYPE).filter_map(|r| Some(Archetype { names: [u32_(r, 0x74)?, u32_(r, 0x78)?], asset: u32_(r, 0x88)?, path: u64_(r, 8)?, reach: distance(&l, ARCHETYPE, r, 0x38) })).collect();
    Ok(out)
}

/// What an interior is made of, in its own space.
pub struct Inside {
    pub name: u32,
    pub things: Vec<Place>,
    /// Name, and which things stand in it.
    pub rooms: Vec<(u32, usize)>,
    pub sets: Vec<(u32, Vec<Place>)>,
}

pub fn insides(d: &[u8], virt: usize) -> Result<Vec<Inside>> {
    let l = Layout::any(d, virt)?;
    let (Some(name), Some(things)) = (l.place(INSIDE, 0x66D9_CB52), l.place(INSIDE, 0xCCAB_9307)) else { return Ok(Vec::new()) };
    let entities = |r: &[u8], at: usize| -> Vec<Place> { l.list(r, at, 8).chunks_exact(8).filter_map(|p| l.resolve(u64_(p, 0)?).and_then(|(c, r)| entity(&l, c, r))).collect() };
    let member = |c, n| l.place(c, n).zip(l.size(c));
    let out = l.records(INSIDE).filter_map(|r| {
        let mut rooms = Vec::new();
        if let (Some(at), Some((title, size)), Some(who)) = (l.place(INSIDE, 0xCD20_D7A8), member(ROOM, hash::joaat("name")), l.place(ROOM, 0x8E05_312C)) {
            rooms = l.list(r, at, size).chunks_exact(size).filter_map(|x| Some((u32_(x, title)?, l.list(x, who, 4).len() / 4))).collect();
        }
        let mut sets = Vec::new();
        if let (Some(at), Some((title, size)), Some(who)) = (l.place(INSIDE, 0x45BC_B930), member(SET, hash::joaat("name")), l.place(SET, 0xCCAB_9307)) {
            sets = l.list(r, at, size).chunks_exact(size).filter_map(|x| Some((u32_(x, title)?, entities(x, who)))).collect();
        }
        Some(Inside { name: u32_(r, name)?, things: entities(r, things), rooms, sets })
    }).collect();
    Ok(out)
}

fn turned(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v);
    let w = cross(u, std::array::from_fn(|k| t[k] + q[3] * v[k]));
    std::array::from_fn(|k| v[k] + 2.0 * w[k])
}

/// The turn `b`, then `a`.
fn after(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1], a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0], a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3], a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2]]
}

/// A thing of an interior where it stands in the world.
fn moved(p: &Place, home: &Place) -> Place {
    let at = turned(home.rot, p.pos);
    Place { pos: std::array::from_fn(|k| at[k] + home.pos[k]), rot: after(home.rot, p.rot), kind: 3, ..p.clone() }
}

/// Finds the entry that holds the model of a placement.
#[derive(Default)]
struct Models {
    by64: HashMap<u64, u32>,
    by32: HashMap<u32, u32>,
    alias: HashMap<u32, (u32, u64, f32)>,
    /// Models that lie with others in one file: by joaat of their name.
    held: HashMap<u32, u32>,
}

impl Models {
    fn find(&self, p: &Place) -> Option<u32> {
        let alias = self.alias.get(&p.name);
        self.by64.get(&p.model).or_else(|| self.by32.get(&p.name)).or_else(|| self.held.get(&p.name)).or_else(|| self.by32.get(&alias?.0)).or_else(|| self.held.get(&alias?.0)).or_else(|| self.by64.get(&alias?.1)).copied()
    }
    fn reach(&self, p: &Place) -> f32 {
        if p.reach > 0.0 { p.reach } else { self.alias.get(&p.name).map(|a| a.2).filter(|r| *r > 0.0).unwrap_or(120.0) }
    }
}

/// One line of `places.bin`.
fn row(p: &Place, model: u32, file: u32, reach: f32) -> [u8; 52] {
    let mut b = [0u8; 52];
    let mut at = 0;
    let mut put = |v: &[u8]| { b[at..at + v.len()].copy_from_slice(v); at += v.len(); };
    p.pos.iter().for_each(|v| put(&v.to_le_bytes()));
    p.rot.iter().for_each(|v| put(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()));
    p.scale.iter().chain([&reach, &p.near]).for_each(|v| put(&v.to_le_bytes()));
    [model, p.name, file].iter().for_each(|v| put(&v.to_le_bytes()));
    put(&[p.level, p.kind, 0, 0]);
    b
}

struct Job<'a> {
    a: &'a Archive,
    e: &'a Entry,
}

/// `at` of `all`, said on stderr so that a window can show it.
fn step(done: &AtomicUsize, all: usize, what: &str) {
    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
    if n % 500 == 0 || n == all {
        eprintln!("step {what} {n} {all}");
    }
}

pub fn build(ctx: &Ctx, game: &Path, out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    eprintln!("step open 0 0");
    // the game's own: mods may keep copies of archives in folders beside them
    let mut archives = ctx.archives(game)?;
    archives.retain(|a| a.label.split_once(".rpf").is_none_or(|(top, _)| !top.contains('/') || top.starts_with("pack/")));
    let all: Vec<Job> = archives.iter().flat_map(|a| a.entries.iter().filter(|e| e.first > 0).map(move |e| Job { a, e })).collect();
    let of = |x: &str| { let x = ctx.exe.platform.ext(x); all.iter().filter(move |j| j.e.kind.and_then(|t| ctx.exe.ext(t)) == Some(&x[1..])).collect::<Vec<_>>() };
    let path = |j: &Job| format!("{}/{}", j.a.label, ctx.name(j.e));

    // every model there is, by both of its name hashes
    let mut models = Models::default();
    let shapes: Vec<&Job> = ["dr", "ft"].iter().flat_map(|x| of(x)).collect();
    for (i, j) in shapes.iter().enumerate() {
        models.by64.entry(j.e.name).or_insert(i as u32);
        let short = j.e.short.filter(|h| *h != 0).or_else(|| ctx.names.get(j.e.name).map(|n| hash::joaat(n.rsplit('/').next().unwrap_or(n))));
        if let Some(h) = short {
            models.by32.entry(h).or_insert(i as u32);
        }
    }
    // files with several models: what stands far away, and much of the interiors. Those of characters stand nowhere
    let groups: Vec<&Job> = of("dd").into_iter().filter(|j| !j.a.label.contains("metapeds")).collect();
    let done = AtomicUsize::new(0);
    let names: Vec<Vec<u32>> = groups.par_iter().map(|j| {
        step(&done, groups.len(), "groups");
        j.a.read(&ctx.exe, j.e).map(|d| crate::model::member_names(&d, j.e.first as usize)).unwrap_or_default()
    }).collect();
    let held: Vec<(usize, u32)> = names.iter().enumerate().flat_map(|(g, n)| n.iter().map(move |h| (g, *h))).collect();
    for (i, (_, h)) in held.iter().enumerate() {
        models.held.entry(*h).or_insert((shapes.len() + i) as u32);
    }
    let types = of("typ");
    let done = AtomicUsize::new(0);
    let sets: Vec<(Vec<Archetype>, Vec<Inside>)> = types.par_iter().map(|j| {
        step(&done, types.len(), "types");
        j.a.read(&ctx.exe, j.e).and_then(|d| Ok((archetypes(&d, j.e.first as usize)?, insides(&d, j.e.first as usize)?))).unwrap_or_default()
    }).collect();
    let (sets, inside): (Vec<_>, Vec<_>) = sets.into_iter().unzip();
    let mut rooms: HashMap<u32, Inside> = HashMap::new();
    for i in inside.into_iter().flatten() {
        rooms.entry(i.name).or_insert(i);
    }
    for a in sets.into_iter().flatten() {
        for n in a.names.into_iter().filter(|n| *n != 0) {
            let old = models.alias.entry(n).or_insert((a.asset, a.path, a.reach));
            old.2 = old.2.max(a.reach);
        }
    }

    let maps = of("map");
    let done = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    let placed: Vec<(Vec<Place>, Vec<[u8; 20]>, Vec<ground::Piece>)> = maps.par_iter().map(|j| {
        step(&done, maps.len(), "maps");
        match j.a.read(&ctx.exe, j.e).and_then(|d| Ok((read(&d, j.e.first as usize)?, lights(&d, j.e.first), ground::grass(&d, j.e.first as usize)))) {
            Ok(x) => x,
            Err(err) => { eprintln!("{}: {err:#}", path(j)); failed.fetch_add(1, Ordering::Relaxed); Default::default() }
        }
    }).collect();
    eprintln!("step write 0 0");

    // a number for every model that stands somewhere, then the squares
    let (mut used, mut list): (HashMap<u32, u32>, Vec<u32>) = Default::default();
    let mut squares: BTreeMap<(usize, i32, i32), Vec<[u8; 52]>> = BTreeMap::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let (mut count, mut missing, mut farthest) = (0usize, 0usize, [0f32; 4]);
    let mut seen = std::collections::HashSet::new();
    let (mut homes, mut extra, mut extras): (Vec<serde_json::Value>, Vec<u8>, usize) = Default::default();
    let mut points: Vec<u8> = Vec::new();
    for (file, (places, ..)) in placed.iter().enumerate() {
        let within: Vec<Place> = places.iter().filter(|p| p.kind == 1).filter_map(|p| rooms.get(&p.name).map(|r| (p, r))).flat_map(|(p, r)| r.things.iter().map(move |t| moved(t, p))).collect();
        for p in places.iter().chain(&within) {
            // a map file that a pack of the game holds again places the same things again
            if !seen.insert((p.name, p.level, p.pos.map(f32::to_bits))) {
                continue;
            }
            count += 1;
            if p.kind == 1 {
                // what its sets hold is kept apart: a viewer shows one when it is asked for
                let mut sets = Vec::new();
                let known = rooms.get(&p.name);
                for (name, things) in known.map_or(&[][..], |r| &r.sets) {
                    let from = extras;
                    for t in things.iter().map(|t| moved(t, p)) {
                        let model = models.find(&t).map_or(NONE, |m| *used.entry(m).or_insert_with(|| { list.push(m); list.len() as u32 - 1 }));
                        extra.extend(row(&t, model, file as u32, models.reach(&t)));
                        extras += 1;
                    }
                    sets.push(serde_json::json!([format!("{name:08x}"), from, extras - from]));
                }
                homes.push(serde_json::json!({ "name": format!("{:08x}", p.name), "at": p.pos, "turn": p.rot, "file": file, "things": known.map(|r| r.things.len()),
                    "rooms": known.map(|r| r.rooms.iter().map(|x| (format!("{:08x}", x.0), x.1)).collect::<Vec<_>>()), "sets": sets }));
                if known.is_some() {
                    continue; // it has no shape of its own
                }
            }
            let model = match models.find(p) {
                Some(m) => *used.entry(m).or_insert_with(|| { list.push(m); list.len() as u32 - 1 }),
                None => { missing += 1; NONE }
            };
            for k in 0..3 {
                lo[k] = lo[k].min(p.pos[k]);
                hi[k] = hi[k].max(p.pos[k]);
            }
            let reach = models.reach(p);
            let layer = LAYERS.iter().position(|l| reach <= l.1).unwrap_or(3);
            farthest[layer] = farthest[layer].max(reach);
            let size = LAYERS[layer].0;
            let b = row(p, model, file as u32, reach);
            if p.kind == 0 && matches!(p.level, 0 | 5) && model != NONE {
                p.pos.iter().for_each(|v| points.extend(v.to_le_bytes()));
                points.extend(model.to_le_bytes());
            }
            squares.entry((layer, (p.pos[0] / size).floor() as i32, (p.pos[1] / size).floor() as i32)).or_default().push(b);
        }
    }
    drop(seen);
    // grass: a line of 64 bytes for each piece, in squares of 512 m, and its plants
    let mut turf: BTreeMap<(i32, i32), Vec<(&ground::Piece, u32, u32)>> = BTreeMap::new();
    let mut known = std::collections::HashSet::new();
    for (file, (.., pieces)) in placed.iter().enumerate() {
        for g in pieces {
            // a pack of the game may hold the same map file again
            if g.plants.is_empty() || !known.insert((g.name, g.mid.map(f32::to_bits), g.lo.map(f32::to_bits), g.plants.len(), g.plants[0])) {
                continue;
            }
            let p = Place { model: g.path, name: g.name, pos: [0.0; 3], rot: [0.0; 4], scale: [1.0; 2], reach: g.reach, near: 0.0, level: 5, kind: 2 };
            let Some(m) = models.find(&p) else { continue };
            let model = *used.entry(m).or_insert_with(|| { list.push(m); list.len() as u32 - 1 });
            turf.entry(((g.mid[0] / 512.0).floor() as i32, (g.mid[1] / 512.0).floor() as i32)).or_default().push((g, model, file as u32));
        }
    }
    drop(known);
    let (mut index, mut bin) = (Vec::new(), std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(out.join("grass.bin"))?));
    let (mut fields, mut plants) = (Vec::new(), 0usize);
    for ((x, y), pieces) in &turf {
        let (line, from) = (index.len() / 64, plants);
        for (g, model, file) in pieces {
            for v in g.lo.iter().chain(&g.size) {
                index.extend(v.to_le_bytes());
            }
            [(plants - from) as u32, g.plants.len() as u32, *model].iter().for_each(|v| index.extend(v.to_le_bytes()));
            g.scale.iter().chain([&g.reach]).chain(&g.mid).for_each(|v| index.extend(v.to_le_bytes()));
            [g.name, *file].iter().for_each(|v| index.extend(v.to_le_bytes()));
            for r in &g.plants {
                bin.write_all(r)?;
            }
            plants += g.plants.len();
        }
        fields.push(serde_json::json!([x, y, line, pieces.len(), from, plants - from]));
    }
    bin.flush()?;
    drop(turf);
    std::fs::write(out.join("grass.idx"), index)?;

    // roads: 32 bytes a stretch, both ends, how wide, what it is and its lanes, in squares of 512 m
    let mut net: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
    for (a, b, wide, kind, lanes) in ground::roads(ctx, &archives) {
        let row = net.entry((((a[0] + b[0]) / 1024.0).floor() as i32, ((a[1] + b[1]) / 1024.0).floor() as i32)).or_default();
        a.iter().chain(&b).chain([&wide]).for_each(|v| row.extend(v.to_le_bytes()));
        row.extend([kind, lanes, 0, 0]);
    }
    let mut stretches = Vec::new();
    let ways: Vec<_> = net.iter().map(|((x, y), rows)| {
        let first = stretches.len() / 32;
        stretches.extend(rows);
        serde_json::json!([x, y, first, rows.len() / 32])
    }).collect();
    std::fs::write(out.join("roads.bin"), &stretches)?;

    let mut bin = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(out.join("places.bin"))?);
    let (mut cells, mut first) = (Vec::with_capacity(squares.len()), 0usize);
    for ((layer, x, y), rows) in &mut squares {
        // what is near one another lies together, so that a viewer can pass over a whole run of rows
        let part = LAYERS[*layer].0 / 16.0;
        let f = |r: &[u8; 52], o: usize| (f32::from_le_bytes(r[o..o + 4].try_into().unwrap()) / part).floor() as i32 & 15;
        rows.sort_by_cached_key(|r| (0..4).fold(0, |k, i| k | (f(r, 0) >> i & 1) << (2 * i) | (f(r, 4) >> i & 1) << (2 * i + 1)));
        rows.iter().try_for_each(|r| bin.write_all(r))?;
        cells.push(serde_json::json!([layer, x, y, first, rows.len()]));
        first += rows.len();
    }
    bin.flush()?;

    let mut by: BTreeMap<(i32, i32), Vec<[u8; 20]>> = BTreeMap::new();
    for l in placed.iter().flat_map(|p| &p.1) {
        let at = |o: usize| (f32::from_le_bytes(l[o..o + 4].try_into().unwrap()) / 512.0).floor() as i32;
        by.entry((at(0), at(4))).or_default().push(*l);
    }
    let mut bin = std::io::BufWriter::new(std::fs::File::create(out.join("lights.bin"))?);
    let (mut lamps, mut first) = (Vec::new(), 0usize);
    for ((x, y), rows) in &by {
        rows.iter().try_for_each(|r| bin.write_all(r))?;
        lamps.push(serde_json::json!([x, y, first, rows.len()]));
        first += rows.len();
    }
    bin.flush()?;

    std::fs::write(out.join("models.txt"), list.iter().map(|&i| match (i as usize).checked_sub(shapes.len()) {
        None => path(shapes[i as usize]) + "\n",
        Some(k) => format!("{}#{:08x}\n", path(groups[held[k].0]), held[k].1),
    }).collect::<String>())?;
    std::fs::write(out.join("points.bin"), &points)?;
    // the words behind the numbers of models that share a file, of interiors, their rooms and sets
    let mut asked: std::collections::HashSet<u32> = list.iter().filter_map(|&i| (i as usize).checked_sub(shapes.len())).map(|k| held[k].1).collect();
    asked.extend(rooms.values().flat_map(|r| std::iter::once(r.name).chain(r.rooms.iter().map(|x| x.0)).chain(r.sets.iter().map(|x| x.0))));
    let words: BTreeMap<String, &str> = ctx.names.all().filter_map(|n| {
        let n = n.rsplit('/').next().unwrap_or(n);
        let n = n.split_once('.').map_or(n, |x| x.0);
        let h = hash::joaat(n);
        asked.contains(&h).then(|| (format!("{h:08x}"), n))
    }).collect();
    std::fs::write(out.join("words.json"), serde_json::to_vec(&words)?)?;
    std::fs::write(out.join("sets.bin"), &extra)?;
    std::fs::write(out.join("interiors.json"), serde_json::to_vec(&homes)?)?;
    std::fs::write(out.join("maps.txt"), maps.iter().map(|j| path(j) + "\n").collect::<String>())?;
    // navigation meshes are named by their square, so they are found without a list of names
    let grid: HashMap<u64, (u32, u32)> = (0..512u32).flat_map(|x| (0..512u32).map(move |y| (hash::name64(&format!("navmesh[{x}][{y}]")), (x, y)))).collect();
    let nav: serde_json::Map<_, _> = of("nv").iter().filter_map(|j| grid.get(&j.e.name).map(|(x, y)| (format!("{x},{y}"), path(j).into()))).collect();
    let mut solid: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for j in of("bn") {
        let tile = j.a.label.rsplit('/').next().unwrap_or("").trim_end_matches(".rpf").to_string();
        let name = ctx.name(j.e);
        if crate::shapes::tile_box(&tile).is_some() && !name.contains("hi@") {
            solid.entry(tile).or_default().push(format!("{}/{name}", j.a.label));
        }
    }
    std::fs::write(out.join("tiles.json"), serde_json::to_vec(&serde_json::json!({ "nav": nav, "solid": solid }))?)?;
    ensure!(count > 0, "no placements were found in the game's map files");
    let layers: Vec<_> = LAYERS.iter().zip(farthest).map(|(l, r)| serde_json::json!([l.0, r])).collect();
    let world = serde_json::json!({ "format": 2, "interiors": homes.len(), "places": count, "missing": missing, "models": list.len(), "maps": maps.len(), "unread": failed.into_inner(),
        "lights": first, "lo": lo, "hi": hi, "layers": layers, "cells": cells, "lamps": lamps, "turf": fields, "plants": plants, "points": points.len() / 16, "roads": stretches.len() / 32, "ways": ways });
    std::fs::write(out.join("world.json"), serde_json::to_vec(&world)?).context("writing world.json")?;
    println!("{}", serde_json::json!({ "places": count, "models": list.len(), "missing": missing, "maps": maps.len(), "lights": first }));
    Ok(())
}

/// The distant lights of a map file, ready for `lights.bin`. Their range lies in a partner file, so it is guessed from how bright they are.
fn lights(d: &[u8], virt: u64) -> Vec<[u8; 20]> {
    if !d.windows(4).step_by(4).take(d.len().min(1 << 16) / 4).any(|w| w == 0xB019_9551u32.to_le_bytes()) {
        return Vec::new();
    }
    let Ok(list) = crate::lights::read(d, virt as usize) else { return Vec::new() };
    list.iter().map(|l| {
        let mut b = [0u8; 20];
        l.place.iter().enumerate().for_each(|(k, v)| b[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes()));
        b[12..15].copy_from_slice(&l.colour);
        b[16..].copy_from_slice(&l.intensity.to_le_bytes());
        b
    }).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pso::making::{Making, Put};

    /// A map file with the given entities: position, rotation, archetype and level.
    pub fn map_file(list: &[([f32; 3], [f32; 4], u32, u8, f32, f32)]) -> (Vec<u8>, u64) {
        let ent: &[_] = &[(1, 0x08, 23, 0, 0), (2, 0x10, 0x34, 0, 0), (3, 0x38, 0x32, 0, 0), (4, 0x44, 0x4A, 0, 0), (5, 0x54, 0x21, 0, 0), (6, 0x58, 0x21, 0, 0), (7, 0x60, 0x21, 0, 0), (8, 0x64, 0x21, 0, 0), (9, 0x7E, 0x60, 0, 0)];
        let map: &[_] = &[(0x100, 0, 7, 0, ENTITY), (0x41, 0xD0, 0x52, 0, 0)];
        let (mut root, mut refs, mut ents) = (vec![0u8; 0x140], Vec::new(), Vec::new());
        for (i, (p, q, name, level, reach, near)) in list.iter().enumerate() {
            let mut r = vec![0u8; 0x80];
            q.iter().enumerate().for_each(|(k, v)| r[0x10 + 4 * k..0x14 + 4 * k].copy_from_slice(&v.to_le_bytes()));
            p.iter().enumerate().for_each(|(k, v)| r[0x38 + 4 * k..0x3C + 4 * k].copy_from_slice(&v.to_le_bytes()));
            r[0x44..0x48].copy_from_slice(&name.to_le_bytes());
            for (o, v) in [(0x54, 1.0f32), (0x58, 1.0), (0x60, *reach), (0x64, *near)] {
                r[o..o + 4].copy_from_slice(&v.to_le_bytes());
            }
            r[0x7E] = *level;
            refs.extend((2u64 | ((i * 0x80) as u64) << 20).to_le_bytes());
            ents.extend(r);
        }
        let n = (list.len() as u16).to_le_bytes();
        root[0xD0..0xD8].copy_from_slice(&3u64.to_le_bytes());
        root[0xD8..0xDA].copy_from_slice(&n);
        root[0xDA..0xDC].copy_from_slice(&n);
        let making = Making::default().class(MAP, 0x140, map).class(ENTITY, 0x80, ent).choices(0x77, &[(0, 1)]);
        making.block(MAP, &[Put::Raw(root)]).block(ENTITY, &[Put::Raw(ents)]).block(0x10, &[Put::Raw(refs)]).resource(1)
    }

    #[test]
    fn a_map_file_gives_what_stands_where() {
        let (d, virt) = map_file(&[([10.0, -20.0, 3.0], [0.0, 0.0, 0.6, 0.8], 0xABCD, 0, 80.0, 0.0), ([1.0, 2.0, 3.0], [0.0; 4], 1, 0, 0.0, 0.0)]);
        let p = read(&d, virt as usize).unwrap();
        assert_eq!(p.len(), 1, "a rotation of length 0 is none");
        assert_eq!((p[0].pos, p[0].name, p[0].rot, p[0].reach), ([10.0, -20.0, 3.0], 0xABCD, [-0.0, -0.0, -0.6, 0.8], 80.0));
    }

    #[test]
    fn a_props_rows_give_its_turn_and_size() {
        // a quarter turn about z, twice as large: x goes to y
        let rows: [f32; 16] = [0.0, -2.0, 0.0, 5.0, 2.0, 0.0, 0.0, 6.0, 0.0, 0.0, 2.0, 7.0, 0.0, 0.0, 0.0, 0.0];
        let b: Vec<u8> = rows.iter().flat_map(|v| v.to_le_bytes()).collect();
        let (pos, q, s) = prop(&b).unwrap();
        assert_eq!(pos, [5.0, 6.0, 7.0]);
        assert!((q[2] - 0.70710677).abs() < 1e-5 && (q[3] - 0.70710677).abs() < 1e-5 && (s[0] - 2.0).abs() < 1e-5, "{q:?} {s:?}");
    }

    /// A drawable of boxes: where each stands (its middle at the bottom) and its size, with one picture.
    fn shape(boxes: &[([f32; 3], [f32; 3])], picture: u64, tile: f32) -> (Vec<u8>, u64) {
        const VIRT: usize = 0x500;
        let v = |o: u64| (0x5000_0000 + o).to_le_bytes();
        let p = |o: u64| (0x6000_0000 + o).to_le_bytes();
        let (mut pos, mut nor, mut uvs, mut tris) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (at, size) in boxes {
            for side in 0..6usize {
                let (a, s) = (side / 2, if side % 2 == 0 { 1.0f32 } else { -1.0 });
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                let first = pos.len() as u32;
                for (i, j) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let mut q = [0f32; 3];
                    (q[a], q[b], q[c]) = (s, i * s, j);
                    let mut n = [0f32; 3];
                    n[a] = s;
                    pos.push([at[0] + q[0] * size[0] / 2.0, at[1] + q[1] * size[1] / 2.0, at[2] + (q[2] + 1.0) * size[2] / 2.0]);
                    nor.push(n);
                    uvs.push([(i + 1.0) / 2.0 * size[b] / tile, (j + 1.0) / 2.0 * size[c] / tile]);
                }
                tris.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
            }
        }
        let n = pos.len();
        let (pn, un) = (12 * n, 24 * n);
        let md = (un + 8 * n + 0x80).next_multiple_of(16);
        let mut d = vec![0u8; VIRT + md + 28 + 4 * tris.len() + 2 * n + 16];
        let mut put = |o: usize, b: &[u8]| d[o..o + b.len()].copy_from_slice(b);
        for (o, b) in [(0x10, v(0x380)), (0x390, v(0x3A0)), (0x3A0, v(0x3B0)), (0x50, v(0x100)), (0x100, v(0x110)), (0x110, v(0x120)), (0x128, v(0x158)), (0x158, v(0x160)), (0x168, v(0x1C0)),
            (0x1A0, v(0x210)), (0x1D8, p(0)), (0x200, v(0x240)), (0x210, v(0x220)), (0x238, p(md as u64)), (0x3C0, v(0x400)), (0x3D0, v(0x410)), (0x400, v(0x430)), (0x460, v(0x470)), (0x478, picture.to_le_bytes())] {
            put(o, &b);
        }
        for o in [0x398, 0x108, 0x156] {
            put(o, &1u16.to_le_bytes());
        }
        put(0x411, &[1]);
        put(0x418, &hash::joaat("DiffuseTex").to_le_bytes());
        put(0x228, &4096u32.to_le_bytes());
        put(0x22C, &4u16.to_le_bytes());
        for (slot, at, size, ty) in [(0usize, 0x80usize, 12u8, 6u8), (4, 0x80 + pn, 12, 6), (28, 0x80 + un, 8, 0x10)] {
            put(0x240 + 4 * slot, &(at as u32).to_le_bytes());
            put(0x240 + 0xD0 + slot, &[size]);
            put(0x240 + 0x104 + slot, &[ty]);
        }
        for i in 0..n {
            for k in 0..3 {
                put(VIRT + 0x80 + 12 * i + 4 * k, &pos[i][k].to_le_bytes());
                put(VIRT + 0x80 + pn + 12 * i + 4 * k, &nor[i][k].to_le_bytes());
            }
            put(VIRT + 0x80 + un + 8 * i, &uvs[i][0].to_le_bytes());
            put(VIRT + 0x84 + un + 8 * i, &uvs[i][1].to_le_bytes());
        }
        let md = VIRT + md;
        put(md, &1u16.to_le_bytes());
        put(md + 4, &(tris.len() as u32).to_le_bytes());
        put(md + 8, &(n as u32).to_le_bytes());
        for (i, t) in tris.iter().enumerate() {
            put(md + 28 + 4 * i, &(t[0] | t[1] << 7 | t[2] << 14).to_le_bytes());
        }
        for i in 0..n {
            put(md + 28 + 4 * tris.len() + 2 * i, &(i as u16).to_le_bytes());
        }
        (d, VIRT as u64)
    }

    /// A sound bank of plain tones, and of the Opus file that NYXARA_OPUS names.
    fn bank(tones: &[f32]) -> Vec<u8> {
        let mut data: Vec<(u32, u8, u16, u32, Vec<u8>)> = tones.iter().enumerate().map(|(i, f)| {
            let pcm: Vec<u8> = (0..36_000).flat_map(|t| (((t as f32 * f * std::f32::consts::TAU / 24_000.0).sin() * 9000.0) as i16).to_le_bytes()).collect();
            (0x100 + i as u32, 0u8, 24_000, 36_000, pcm)
        }).collect();
        if let Some(b) = std::env::var_os("NYXARA_OPUS").and_then(|f| std::fs::read(f).ok()) {
            let crate::opus::Opus { packets, samples } = crate::opus::Opus::read(&b).unwrap();
            let (mut all, mut page) = (Vec::new(), Vec::new());
            for k in packets {
                if page.len() + k.len() + 2 > 0x800 {
                    page.resize(0x800, 0);
                    all.append(&mut page);
                }
                page.extend((k.len() as u16).to_le_bytes());
                page.extend(k);
            }
            page.resize(0x800, 0);
            all.append(&mut page);
            data.push((0xABCDE, 0x0B, 48_000, samples.unwrap() as u32, all));
        }
        let n = data.len();
        let head = 0x10 + 4 * n + 16 * n;
        let mut out = b"ADAT".to_vec();
        [0xFF00_0001u32, n as u32, head as u32].iter().for_each(|v| out.extend(v.to_le_bytes()));
        data.iter().for_each(|s| out.extend((s.0 | 2 << 29).to_le_bytes()));
        let infos = head.next_multiple_of(16);
        let mut at = (infos + 0x20 * n).next_multiple_of(0x800);
        for (i, s) in data.iter().enumerate() {
            out.extend((0x76u64 << 56 | 0x20 << 28 | (infos + 0x20 * i) as u64).to_le_bytes());
            out.extend((0x55u64 << 56 | (s.4.len() as u64) << 28 | at as u64).to_le_bytes());
            at = (at + s.4.len()).next_multiple_of(0x800);
        }
        out.resize(infos, 0);
        for s in &data {
            let mut h = [0u8; 0x20];
            h[..4].copy_from_slice(&s.3.to_le_bytes());
            h[4..8].fill(0xFF);
            h[8..10].copy_from_slice(&s.2.to_le_bytes());
            h[0x1C] = s.1;
            out.extend(h);
        }
        for s in &data {
            out.resize(out.len().next_multiple_of(0x800), 0);
            out.extend(&s.4);
        }
        out
    }

    /// Writes a small made-up city into the folder NYXARA_CITY, in the game's own formats, to try the window with.
    #[test]
    #[ignore = "writes files: NYXARA_CITY=<folder> cargo test -- --ignored a_city_to_try_with"]
    fn a_city_to_try_with() {
        use nyxara_core::table::{NAME, PLACE, RESOURCE_PLACE, SHORT_HASH};
        let dir = std::path::PathBuf::from(std::env::var_os("NYXARA_CITY").unwrap());
        let still = [0.0f32, 0.0, 0.0, 1.0];
        let name = |n: &str| hash::joaat(n);
        let mut near = Vec::new();
        let mut far = Vec::new();
        // NYXARA_CITY_SIZE: blocks from the middle to the edge
        let size: i32 = std::env::var("NYXARA_CITY_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
        for x in -size..size {
            for y in -size..size {
                let (a, b) = (x as f32 * 64.0 + 32.0, y as f32 * 64.0 + 32.0);
                if x % 4 == 0 || y % 4 == 0 { continue }
                let turn = ((x * 7 + y * 13).rem_euclid(4)) as f32 * std::f32::consts::FRAC_PI_4;
                let q = [0.0, 0.0, (turn / 2.0).sin(), (turn / 2.0).cos()];
                let (n, l) = if (x * x + y * y) < 30 { ("ss_tower_01", "ss_tower_01_lod") } else { ("ss_house_01", "ss_house_01_lod") };
                near.push(([a, b, 2.0], q, name(n), 0u8, 350.0f32, 0.0f32));
                far.push(([a, b, 2.0], q, name(l), 1, 4000.0, 350.0));
                near.push(([a + 22.0, b - 22.0, 2.0], still, name("prop_palm_01"), 5, 150.0, 0.0));
            }
        }
        far.push(([0.0, 0.0, 0.0], still, name("ss_ground_01"), 4, 20_000.0, 0.0));
        let tower: Vec<_> = (0..4).map(|i| ([0.0, 0.0, 28.0 * i as f32], [30.0 - 5.0 * i as f32, 30.0 - 5.0 * i as f32, 28.0])).collect();
        type File = (&'static str, Option<u8>, Vec<u8>, u64);
        let res = |n: &'static str, ty: u8, (bytes, virt): (Vec<u8>, u64)| -> File { (n, Some(ty), bytes, virt) };
        let file = |n: &'static str, bytes: Vec<u8>| -> File { (n, None, bytes, 0) };
        // an archive in the clear: its table, then the files as they are
        let make = |path: &str, mut files: Vec<File>| {
            files.sort_by_key(|f| hash::name64(f.0));
            let n = files.len();
            let cols = [(PLACE, 24usize), (NAME, 8), (RESOURCE_PLACE, 20), (SHORT_HASH, 4)];
            let (index, data) = (0x40 + 96, (0x40 + 96 + 4 * n).next_multiple_of(8));
            let size = (data + 56 * n).next_multiple_of(16);
            let mut t = vec![0u8; size];
            t[..4].copy_from_slice(b"9FPR");
            t[4..8].copy_from_slice(&(size as u32).to_le_bytes());
            t[8..12].copy_from_slice(&(size as u32).to_le_bytes());
            (t[0x19], t[0x20], t[0x24], t[0x2C], t[0x2D]) = (b'z', 4, n as u8, 1, 0x0F);
            let (mut off, mut body, mut at) = (0usize, Vec::new(), Vec::new());
            for (j, (h, w)) in cols.iter().enumerate() {
                let o = 0x40 + 24 * j;
                t[o..o + 8].copy_from_slice(&h.to_le_bytes());
                t[o + 8..o + 12].copy_from_slice(&(n as u32).to_le_bytes());
                t[o + 12..o + 16].copy_from_slice(&(off as u32).to_le_bytes());
                t[o + 16] = *w as u8;
                at.push(data + off);
                off += w * n;
            }
            for (i, (name, ty, bytes, virt)) in files.iter().enumerate() {
                let place = (size + body.len()) as u64;
                body.extend(bytes);
                body.resize(body.len().next_multiple_of(16), 0);
                let stored = (size + body.len()) as u64 - place;
                let r = *virt > 0;
                t[index + 4 * i..index + 4 * i + 4].copy_from_slice(&[if r { 0xFF } else { i as u8 }, i as u8, if r { i as u8 } else { 0xFF }, i as u8]);
                let mut put = |o: usize, b: &[u8]| t[o..o + b.len()].copy_from_slice(b);
                put(at[1] + 8 * i, &hash::name64(name).to_le_bytes());
                put(at[3] + 4 * i, &hash::joaat(name).to_le_bytes());
                if r {
                    let o = at[2] + 20 * i;
                    [*virt as u32, (stored - virt) as u32, (stored >> 4) as u32, (place >> 4) as u32].iter().enumerate().for_each(|(k, v)| put(o + 4 * k, &v.to_le_bytes()));
                    put(o + 16, &[ty.unwrap()]);
                } else {
                    let o = at[0] + 24 * i;
                    put(o, &(place >> 4).to_le_bytes());
                    put(o + 5, &[0xFF]);
                    put(o + 8, &(stored >> 4).to_le_bytes());
                    put(o + 16, &(bytes.len() as u64).to_le_bytes());
                }
            }
            t.extend(body);
            std::fs::write(dir.join(path), t).unwrap();
        };
        let mut files = vec![
            res("ss_tower_01", 2, shape(&tower, 2, 10.0)), res("ss_tower_01_lod", 2, shape(&[([0.0; 3], [26.0, 26.0, 110.0])], 1, 10.0)),
            res("ss_house_01", 2, shape(&[([0.0; 3], [26.0, 18.0, 8.0]), ([4.0, 0.0, 8.0], [14.0, 14.0, 5.0])], 2, 6.0)), res("ss_house_01_lod", 2, shape(&[([0.0; 3], [26.0, 18.0, 9.0])], 1, 6.0)),
            res("prop_palm_01", 2, shape(&[([0.0; 3], [0.7, 0.7, 9.0]), ([0.0, 0.0, 9.0], [6.0, 1.0, 0.5]), ([0.0, 0.0, 9.0], [1.0, 6.0, 0.5])], 1, 2.0)),
            res("ss_ground_01", 2, shape(&[([0.0, 0.0, -4.0], [size as f32 * 132.0, size as f32 * 132.0, 6.0])], 2, 40.0)),
        ];
        // a map file counts its entities in 16 bits, as the game's do
        for (kind, list) in [("hd", &near), ("lod", &far)] {
            for (i, part) in list.chunks(40_000).enumerate() {
                files.push(res(Box::leak(format!("ss_{kind}_{:02}", i + 1).into_boxed_str()), 73, map_file(part)));
            }
        }
        make("levels.rpf", files);
        make("audio.rpf", vec![file("audio/sfx/weapons.awc", bank(&[220.0, 440.0, 660.0])), file("audio/speech/lucia_01.awc", bank(&[330.0]))]);
        std::fs::write(dir.join("names.txt"), ["ss_tower_01", "ss_tower_01_lod", "ss_house_01", "ss_house_01_lod", "prop_palm_01", "ss_ground_01", "ss_hd_01", "ss_lod_01", "audio/sfx/weapons.awc", "audio/speech/lucia_01.awc"].join("\n") + "\n").unwrap();
    }
}
