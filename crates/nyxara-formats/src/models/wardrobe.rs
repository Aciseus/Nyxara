//! Who wears what. `character_kits_streamed.rpf` holds a kit for each character (2,715 of them): its items (record
//! 0xF795E8BA: an id, variants with the model and base colour of each, a colour preset) and its outfits (record 0xA9D57751: a
//! list of an item's id and the variant's key, 0 for the first). An item without variants of its own has its parent's, which
//! may be in the kits' shared file, `character_kits_streamed`. They are read once and kept beside the name list, because
//! half a gigabyte has to be unpacked for them.

use nyxara_core::Ctx;

use nyxara_core::error::{Context, Result};
use nyxara_core::{hash, rpf::{Archive, Entry}};
use nyxara_formats::{cover, hair, looks, model, pso, roots, surface, zones};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const FORMAT: u64 = 5;
const ITEM: u32 = 0xF795_E8BA;
const VARIANT: u32 = 0x37E5_2277;
const OUTFIT: u32 = 0xA9D5_7751;
const WORN: u32 = 0x67E5_4CB2;
/// The key of the hair's colour, a joaat of `hair_color_presets_database`.
const DYE: u32 = 0xF7B1_4EB8;
/// Of a variant: the layer that the regions of its vertices belong to, and what it hides of layers.
const LAYER: u32 = 0x1D52_BC91;
const HIDES: u32 = 0x35FF_19D7;

/// A model, the base colour its kit gives it, the preset of its colours and the colour of hair (0 for none).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Part {
    pub model: u64,
    pub colour: u64,
    pub preset: u32,
    pub dye: u32,
    /// The palette of what has zones (`zones.rs`) and the row of each; 0 for none.
    pub palette: u32,
    pub rows: [u8; 3],
    /// What is painted on the skin under hair (`roots.rs`); 0 when the item does not say.
    pub under: u32,
    /// The layer of its regions, 0 for none.
    pub layer: u32,
    /// Which of the wardrobe's `covers` it is, counted from 1; 0 when it hides nothing.
    pub hides: u32,
}

impl Part {
    /// The part as one sees it, without what it hides of others.
    fn seen(&self) -> Part {
        Part { layer: 0, hides: 0, ..*self }
    }
}

/// Whether two outfits look the same.
fn alike(a: &[Part], b: &[Part]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.seen() == b.seen())
}

/// What of other layers is not seen under something: for each layer its regions.
pub type Cover = Vec<(u32, cover::Regions)>;

/// Every cover once, while kits are read by many at the same time.
#[derive(Default)]
struct Covers(std::sync::Mutex<(Vec<Cover>, HashMap<Cover, u32>)>);

impl Covers {
    fn number(&self, cover: Cover) -> u32 {
        if cover.is_empty() {
            return 0;
        }
        let mut kept = self.0.lock().unwrap();
        if let Some(&n) = kept.1.get(&cover) {
            return n;
        }
        kept.0.push(cover.clone());
        let n = kept.0.len() as u32;
        kept.1.insert(cover, n);
        n
    }
}

#[derive(Default)]
pub struct Wardrobe {
    /// Each character with the parts of each of its outfits.
    pub people: Vec<(String, Vec<Vec<Part>>)>,
    /// A part as the first character wears it.
    pub parts: HashMap<u64, Part>,
    pub covers: Vec<Cover>,
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()))
}

/// An item: the one it is made from, its preset, its hair colour, what is painted under it, the rows of its palette, and its variants by key. What it lacks is its parent's.
struct Item {
    parent: u32,
    preset: u32,
    dye: u32,
    under: u32,
    /// As the kit gives them, which may be nothing.
    rows: (u32, [u8; 3]),
    variants: Vec<(u32, Part)>,
    /// The layer of every variant and what it hides, by its key.
    covers: Vec<(u32, u32, u32)>,
}

type Items = HashMap<u32, Item>;

fn items(l: &pso::Layout, covers: &Covers) -> Result<Vec<(u32, Item)>> {
    let at = |c, n| l.place(c, n).context("a kit of another form");
    let (id, parent, at_variants, preset) = (at(ITEM, 0x6512_1749)?, at(ITEM, 0x080E_EC39)?, at(ITEM, 0xEBAC_F18C)?, at(ITEM, 0xE13E_BAF8)?);
    let (key, maps, wide) = (at(VARIANT, 0x3EAD_DCD7)?, at(VARIANT, 0xE7CB_9E1B)?, l.size(VARIANT).context("a kit of another form")?);
    let tags = l.place(ITEM, 0x12F8_5293);
    let palette = (|| Some((l.place(ITEM, 0x5ECF_9331)?, [l.place(ITEM, 0xC4D7_5D79)?, l.place(ITEM, 0xF4FB_3DEC)?, l.place(ITEM, 0xAB5D_2A85)?])))();
    // what a kit says of an item besides is a map of keys, each with values
    let said = |r: &[u8], what: u32| -> Option<u32> {
        let (class, wide, pairs) = l.map(r, tags?)?;
        let (key, values) = (l.place(class, 0x6098_A50E)?, l.place(class, 0x063F_A3F2)?);
        pairs.chunks_exact(wide).find(|t| u32_at(t, key) == what).map(|t| u32_at(l.list(t, values, 4), 0))
    };
    let (layer, hides) = (l.place(VARIANT, LAYER), l.place(VARIANT, HIDES));
    let hidden = |v: &[u8]| -> Option<Cover> {
        let (class, wide, pairs) = l.map(v, hides?)?;
        let (key, set) = (l.place(class, 0x6098_A50E)?, l.place(class, 0x063F_A3F2)?);
        Some(pairs.chunks_exact(wide).filter_map(|p| Some((u32_at(p, key), p.get(set..set + 32)?.try_into().ok()?))).filter(|p| p.1 != [0; 32]).collect())
    };
    Ok(l.records(ITEM).map(|r| {
        let preset = u32_at(r, preset);
        let (dye, under) = (said(r, DYE).unwrap_or(0), said(r, roots::TAG).unwrap_or(0));
        let rows = palette.map_or((0, [255; 3]), |(p, of)| (u32_at(r, p), of.map(|o| r.get(o).copied().unwrap_or(255))));
        let variants = l.list(r, at_variants, wide).chunks_exact(wide).map(|v| (u32_at(v, key), Part { model: u64_at(v, maps), colour: u64_at(v, maps + 8), preset, dye, under, ..Default::default() })).filter(|x| x.1.model != 0).collect();
        let covers = l.list(r, at_variants, wide).chunks_exact(wide).map(|v| (u32_at(v, key), layer.map_or(0, |o| u32_at(v, o)), covers.number(hidden(v).unwrap_or_default()))).collect();
        (u32_at(r, id), Item { parent: u32_at(r, parent), preset, dye, under, rows, variants, covers })
    }).collect())
}

/// The part an item puts on, for a variant's key (its first when it has none of that key).
fn part_of(own: &Items, shared: &Items, id: u32, key: u32) -> Option<Part> {
    let next = |id: u32| own.get(&id).or_else(|| shared.get(&id));
    let (palette, rows) = zones::rows(std::iter::successors(next(id), |i| next(i.parent)).take(8).map(|i| i.rows)).unwrap_or_default();
    // what an item does not say of its hair the one it is made from says, also when it has variants of its own
    let said = |of: fn(&Item) -> u32| std::iter::successors(next(id), |i| next(i.parent)).take(8).map(of).find(|&v| v != 0).unwrap_or(0);
    let (dye, under) = (said(|i| i.dye), said(|i| i.under));
    let mine = |of: fn(&(u32, u32, u32)) -> u32| std::iter::successors(next(id), |i| next(i.parent)).take(8).filter_map(|i| i.covers.iter().find(|c| c.0 == key).or(i.covers.first())).map(of).find(|&v| v != 0).unwrap_or(0);
    let (layer, hides) = (mine(|c| c.1), mine(|c| c.2));
    let (mut id, mut preset) = (id, 0);
    for _ in 0..8 {
        let i = next(id)?;
        if preset == 0 {
            preset = i.preset;
        }
        if let Some((_, p)) = i.variants.iter().find(|v| v.0 == key).or(i.variants.first()) {
            return Some(Part { preset, dye, under, palette, rows, layer, hides, ..*p });
        }
        id = i.parent;
    }
    None
}

/// The outfits of one kit, and every part in it.
fn kit(d: &[u8], virt: usize, shared: &Items, covers: &Covers) -> Result<(Vec<Vec<Part>>, Vec<Part>)> {
    let l = pso::Layout::any(d, virt)?;
    let list = items(&l, covers)?;
    let order: Vec<u32> = list.iter().map(|x| x.0).collect();
    let own: Items = list.into_iter().collect();
    let all = own.values().flat_map(|i| i.variants.iter().map(|x| x.1)).collect();
    let mut outfits: Vec<Vec<Part>> = Vec::new();
    let add = |outfits: &mut Vec<Vec<Part>>, parts: Vec<Option<Part>>| {
        let mut worn: Vec<Part> = Vec::new();
        for p in parts.into_iter().flatten() {
            if !worn.iter().any(|q| q.model == p.model) {
                worn.push(p);
            }
        }
        if !worn.is_empty() && !outfits.iter().any(|o| alike(o, &worn)) {
            outfits.push(worn);
        }
    };
    if let (Some(worn), Some(step), Some(which), Some(variant)) = (l.place(OUTFIT, 0xFB5B_B20D), l.size(WORN), l.place(WORN, 0x6512_1749), l.place(WORN, 0x3EAD_DCD7)) {
        for r in l.records(OUTFIT) {
            add(&mut outfits, l.list(r, worn, step).chunks_exact(step).map(|w| part_of(&own, shared, u32_at(w, which), u32_at(w, variant))).collect());
        }
    }
    if outfits.is_empty() && order.len() <= 24 {
        // no outfit is named: everything it has
        add(&mut outfits, order.iter().map(|&i| part_of(&own, shared, i, 0)).collect());
    }
    Ok((outfits, all))
}

fn stamp(game: &Path) -> String {
    let m = std::fs::metadata(game.join("packs.rpf"));
    let when = m.as_ref().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    format!("{FORMAT}:{}:{when}", m.map_or(0, |m| m.len()))
}

impl Wardrobe {
    /// Of the game folder `game`: what was kept, when packs.rpf has not changed since, else read from the kits.
    pub fn open(ctx: &Ctx, game: &Path) -> Result<Wardrobe> {
        let kept: Option<PathBuf> = ctx.names.path.as_ref().and_then(|p| p.parent()).map(|p| p.join("wardrobe.json"));
        let now = stamp(game);
        if let Some(w) = kept.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|v| v["stamp"] == now).and_then(|v| Wardrobe::from(&v)) {
            return Ok(w);
        }
        let covers = Covers::default();
        let shared: Items = match looks::kits(ctx, game) {
            Some(d) => items(&pso::Layout::any(&d, 0)?, &covers)?.into_iter().collect(),
            None => Items::new(),
        };
        let (a, _) = ctx.open(&game.join("packs.rpf/packs/base/data/character_kits_streamed.rpf").to_string_lossy())?;
        let mut read: Vec<(String, Vec<Vec<Part>>, Vec<Part>)> = a.entries.par_iter().filter(|e| !a.is_archive(e) && e.first > 0).filter_map(|e| {
            let (outfits, all) = a.read(&ctx.exe, e).and_then(|d| kit(&d, e.first as usize, &shared, &covers)).ok()?;
            let name = ctx.name(e);
            Some((name.rsplit_once('.').map_or(name.clone(), |x| x.0.to_string()), outfits, all))
        }).collect();
        read.sort_by(|a, b| a.0.cmp(&b.0));
        let mut w = Wardrobe { covers: covers.0.into_inner().unwrap().0, ..Default::default() };
        for i in shared.values() {
            for (_, p) in &i.variants {
                w.know(p);
            }
        }
        for (name, outfits, all) in read {
            for p in outfits.iter().flatten().chain(&all) {
                w.know(p);
            }
            if !outfits.is_empty() {
                w.people.push((name, outfits));
            }
        }
        if let Some(p) = kept {
            let _ = std::fs::write(p, serde_json::to_vec(&w.value(&now))?);
        }
        Ok(w)
    }

    fn know(&mut self, p: &Part) {
        let known = self.parts.entry(p.model).or_insert(*p);
        let (layer, hides) = [*known, *p].iter().find(|x| x.layer != 0).map_or((0, 0), |x| (x.layer, x.hides));
        if known.preset == 0 && p.preset != 0 {
            *known = *p;
        }
        (known.layer, known.hides) = (layer, hides);
    }

    /// A part by its model alone, with the layer it has on those who wear it.
    fn plain(&self, model: u64) -> Part {
        let (layer, hides) = self.parts.get(&model).map_or((0, 0), |p| (p.layer, p.hides));
        Part { model, layer, hides, ..Default::default() }
    }

    fn value(&self, stamp: &str) -> Value {
        let part = |p: &Part| json!([p.model, p.colour, p.preset, p.dye, p.palette, p.rows, p.under, p.layer, p.hides]);
        json!({ "stamp": stamp, "covers": self.covers, "parts": self.parts.values().map(part).collect::<Vec<_>>(),
            "people": self.people.iter().map(|(n, o)| json!([n, o.iter().map(|x| x.iter().map(part).collect::<Vec<_>>()).collect::<Vec<_>>()])).collect::<Vec<_>>() })
    }

    fn from(v: &Value) -> Option<Wardrobe> {
        let part = |v: &Value| Some(Part { model: v[0].as_u64()?, colour: v[1].as_u64()?, preset: v[2].as_u64()? as u32, dye: v[3].as_u64()? as u32, palette: v[4].as_u64()? as u32, rows: [0, 1, 2].map(|k| v[5][k].as_u64().unwrap_or(0) as u8), under: v[6].as_u64()? as u32, layer: v[7].as_u64()? as u32, hides: v[8].as_u64()? as u32 });
        let parts = v["parts"].as_array()?.iter().map(|x| part(x).map(|p| (p.model, p))).collect::<Option<_>>()?;
        let people = v["people"].as_array()?.iter().map(|x| {
            let outfits = x[1].as_array()?.iter().map(|o| o.as_array()?.iter().map(part).collect::<Option<Vec<_>>>()).collect::<Option<Vec<_>>>()?;
            Some((x[0].as_str()?.to_string(), outfits))
        }).collect::<Option<_>>()?;
        Some(Wardrobe { people, parts, covers: serde_json::from_value(v["covers"].clone()).ok()? })
    }
}

/// What of a body a part is: 0 a head, 1 its eyes, 2 teeth, 3 the caps of the eyes, 4 hands and arms, 5 feet and legs, 6 lashes,
/// 7 brows, 8 hair on the body, 9 hair on the legs; none for hair, beards and all that is worn.
fn body(name: &str) -> Option<usize> {
    if name.contains("head_") && !name.starts_with("mannequin") {
        return Some(if name.contains("_eyes") { 1 } else { 0 });
    }
    ["eyes", "teethmodular", "eyecaps", "hand_", "feet_", "lashes", "brows", "bodyhair", "leghair"].iter().position(|p| name.starts_with(p)).map(|i| i + 1)
}

/// What hair a part is: 0 on the head, 1 a beard.
fn hair_of(name: &str) -> Option<usize> {
    let name = name.split_once("_hair").filter(|x| x.0.starts_with("cs_") || x.0.starts_with("player")).map_or(name, |x| &name[x.0.len() + 1..]);
    if name.starts_with("hair") && !name.starts_with("hairaccs") { Some(0) } else { name.starts_with("beard").then_some(1) }
}

/// Whether a part covers the top of the head, or the face.
fn on_head(name: &str) -> bool {
    ["hat", "helmet", "schelmet", "mask", "wrap", "bandana"].iter().any(|p| name.starts_with(p) || name.contains(&format!("_{p}")))
}

/// Whether these parts are something to go out in: a top and trousers, or one piece, and shoes.
pub fn whole(parts: &[String]) -> bool {
    let any = |starts: &[&str]| parts.iter().any(|p| p.split('_').any(|w| starts.iter().any(|s| w.starts_with(s) && w != "shirtless")));
    any(&["shoes", "boots"]) && (any(&["dress", "fullbody"]) || any(&["shirt", "tshirt", "tanktop", "hoodie", "sweatshirt", "jacket", "bodice"]) && any(&["pants", "shorts", "skirt"]))
}

/// How a character can look. Its kit lists the head, the bare hands and feet, and each set of clothes on their own: every set of
/// clothes gets the first head, hands and the rest that it lacks, those that are named for the character before others.
pub fn looks<'a>(who: &str, outfits: &[Vec<Part>], name: impl Fn(u64) -> Option<&'a str>) -> Vec<Vec<Part>> {
    let kind = |p: &Part| name(p.model).and_then(body);
    // whom one plays has two pairs of arms: those one sees through one's own eyes (first person) end above the elbow
    let whole = |p: &&Part| name(p.model).is_none_or(|n| !n.ends_with("_fp"));
    let first: Vec<Option<Part>> = (0..10).map(|k| {
        let mut all = outfits.iter().flatten().filter(whole).filter(|p| kind(p) == Some(k));
        let one = all.next()?;
        Some(*std::iter::once(one).chain(all).find(|p| name(p.model).is_some_and(|n| n.starts_with(who))).unwrap_or(one))
    }).collect();
    let mut out: Vec<Vec<Part>> = Vec::new();
    let dressed: Vec<&Vec<Part>> = outfits.iter().filter(|o| o.iter().any(|p| kind(p).is_none())).collect();
    let bare: Vec<Part> = Vec::new();
    // who has the same hair (or beard) in all outfits that have any has it in the others too; who has many is bald in the others
    let own = [0, 1].map(|k| {
        let mut all = outfits.iter().flatten().filter(|p| name(p.model).and_then(hair_of) == Some(k));
        let one = *all.next()?;
        all.all(|p| p.model == one.model).then_some(one)
    });
    for o in if dressed.is_empty() { vec![&bare] } else { dressed } {
        let mut worn = o.clone();
        // the first kit of some animals names no colours for a coat that has none of its own: they are as in the next
        if nyxara_formats::zones::is_animal(who) && worn.iter().all(|p| p.palette == 0) {
            let next = outfits.iter().find(|o| o.iter().any(|q| q.palette != 0)).map_or(&[][..], |o| o);
            let piece = |p: &Part| name(p.model).and_then(|n| ["_body_", "_head_", "_horn_"].iter().position(|k| n.contains(k) && !n.contains("_fur_")));
            for p in &mut worn {
                let all = || next.iter().filter(|q| q.palette != 0);
                if let Some(q) = all().find(|q| q.model == p.model).or_else(|| all().find(|q| piece(p).is_some() && piece(q) == piece(p))) {
                    (p.palette, p.rows) = (q.palette, q.rows);
                }
            }
        }
        for (k, p) in first.iter().enumerate() {
            if let Some(p) = p.filter(|_| !o.iter().any(|q| kind(q) == Some(k))) {
                worn.push(p);
            }
        }
        for (k, p) in own.iter().enumerate() {
            let has = |f: &dyn Fn(&str) -> bool| o.iter().any(|q| name(q.model).is_some_and(f));
            if let Some(p) = p.filter(|_| !has(&|n| hair_of(n) == Some(k) || on_head(n))) {
                worn.push(p);
            }
        }
        if !worn.is_empty() && !out.iter().any(|o| alike(o, &worn)) {
            out.push(worn);
        }
    }
    out
}

/// Where the models of clothes and bodies are: name64 to archive and entry. A model's own form is taken, not its close or far one.
/// And the skeletons, which are in an archive of their own.
pub struct Racks {
    parts: HashMap<u64, (std::sync::Arc<Archive>, Entry)>,
    frames: Archive,
    /// The strands of hair: the archive, and its entries by their names, which are that of a part and a piece of it.
    hair: Option<(Archive, BTreeMap<String, Entry>)>,
    /// The colours of hair.
    dyes: HashMap<u32, hair::Dye>,
    /// Skeletons by name, as they were asked for.
    kept: std::sync::Mutex<HashMap<String, Vec<model::Bone>>>,
}

impl Racks {
    pub fn open(ctx: &Ctx, game: &Path) -> Result<Racks> {
        let (packs, _) = ctx.open(&game.join("packs.rpf").to_string_lossy())?;
        let dd = ctx.exe.platform.ext("dd");
        let mut parts = HashMap::new();
        for e in packs.entries.iter().filter(|e| packs.is_archive(e) && ctx.name(e).contains("metapeds")) {
            let Ok((a, None)) = ctx.open(&game.join("packs.rpf").join(ctx.name(e)).to_string_lossy().replace('\\', "/")) else { continue };
            let a = std::sync::Arc::new(a);
            for e in a.entries.iter().filter(|e| e.first > 0 && ctx.name(e).ends_with(&dd)) {
                parts.entry(e.name).or_insert((a.clone(), e.clone()));
            }
        }
        let (frames, _) = ctx.open(&game.join("packs.rpf/packs/base/models/metaped_fragments.rpf").to_string_lossy())?;
        let end = ctx.exe.platform.ext("sm");
        let hair = ctx.open(&game.join("packs.rpf/packs/base/secondary_motion/characters_secondary_motion.rpf").to_string_lossy()).ok().map(|(a, _)| {
            let by = a.entries.iter().filter_map(|e| Some((ctx.name(e).strip_suffix(&end)?.to_string(), e.clone()))).collect();
            (a, by)
        });
        let table = |name: &str| -> Result<String> {
            let (a, e) = ctx.open(&game.join(format!("packs.rpf/packs/base/secondary_motion/material_databases/{name}{}", ctx.exe.platform.ext("mt"))).to_string_lossy().replace('\\', "/"))?;
            nyxara_formats::rbf::to_xml(&a.read(&ctx.exe, &e.context("it is an archive")?)?)
        };
        let dyes = table("hair_color_database").and_then(|c| hair::dyes(&c, &table("hair_color_presets_database")?)).unwrap_or_else(|e| {
            eprintln!("the colours of hair: {e:#}");
            HashMap::new()
        });
        Ok(Racks { parts, frames, hair, dyes, kept: Default::default() })
    }

    /// The strands of a part, piece by piece, each in its finest form that reads.
    fn strands(&self, ctx: &Ctx, part: &str) -> Vec<hair::Strands> {
        let stem = part.rsplit_once('.').map_or(part, |x| x.0);
        let stem = stem.strip_suffix("_full").unwrap_or(stem);
        let Some((a, by)) = &self.hair else { return Vec::new() };
        let of = |stem: String| -> Vec<_> { by.range(stem.clone()..).take_while(|x| x.0.starts_with(&stem)).filter(|x| !["_lod1", "_lod2", "_lod3"].iter().any(|l| x.0.ends_with(l))).collect() };
        let mut all = of(format!("{stem}_"));
        // fur that differs by its colours alone has no strands of its own: it grows like the animal's usual fur
        if let Some((who, place)) = stem.split_once("_fur_").filter(|_| all.is_empty()) {
            let (place, kind) = place.split_once('_').unwrap_or((place, ""));
            let long = kind.split('_').next().unwrap_or_default();
            all = [long, "medium", "short", "long"].iter().map(|l| of(format!("{who}_fur_{place}_{l}_00_"))).find(|l| !l.is_empty()).unwrap_or_default();
        }
        all.into_par_iter().filter_map(|(n, e)| {
            [Some(e), by.get(&format!("{n}_lod1"))].into_iter().flatten().find_map(|e| hair::strands(&a.read(&ctx.exe, e).ok()?))
        }).collect()
    }

    /// The bones of a skeleton, by its name.
    fn bones(&self, ctx: &Ctx, name: &str) -> Option<Vec<model::Bone>> {
        if let Some(b) = self.kept.lock().unwrap().get(name) {
            return Some(b.clone());
        }
        let file = format!("{name}{}", ctx.exe.platform.ext("ft"));
        let e = self.frames.entries.iter().find(|e| ctx.name(e) == file)?;
        let d = self.frames.read(&ctx.exe, e).ok()?;
        let b = model::drawables(&d, e.first as usize).ok()?.into_iter().map(|d| d.bones).find(|b| b.iter().any(|b| b.parent.is_some()))?;
        self.kept.lock().unwrap().insert(name.to_string(), b.clone());
        Some(b)
    }
}

/// The bones of all bodies in the game: the file with the skeletons has the people's and one for each kind of animal.
pub fn bodies(ctx: &Ctx, game: &Path) -> Result<nyxara_formats::scene::Bodies> {
    let (frames, _) = ctx.open(&game.join("packs.rpf/packs/base/models/metaped_fragments.rpf").to_string_lossy())?;
    let end = ctx.exe.platform.ext("ft");
    let all: Vec<(String, std::collections::HashSet<u32>)> = frames.entries.par_iter().filter_map(|entry| {
        let name = ctx.name(entry).strip_suffix(&end)?.to_string();
        let contents = frames.read(&ctx.exe, entry).ok()?;
        let bones = model::drawables(&contents, entry.first as usize).ok()?.into_iter().flat_map(|drawable| drawable.bones).map(|bone| bone.hash).collect();
        Some((name, bones))
    }).collect();
    let (mut animals, people): (Vec<_>, Vec<_>) = all.into_iter().filter(|body| body.1.len() > 1).partition(|body| body.0.starts_with("cr"));
    animals.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(nyxara_formats::scene::Bodies { people: people.into_iter().flat_map(|body| body.1).collect(), animals })
}

/// The skeletons that may be the one of a character, the likeliest first: its own (animals), one of its kind, or the body its
/// clothes are cut for. `_mr1_` in the name of a part is a man's cut, `_fr1_` a woman's, `b` for `r` the broad ones and `x` the
/// largest; children have one of their own.
pub fn frames(name: &str, parts: &[String]) -> Vec<String> {
    let mut out = vec![name.to_string()];
    if let Some((stem, "00" | "01" | "02" | "03")) = name.rsplit_once('_') {
        out.push(format!("{stem}_00"));
    }
    let count = |tag: &str| parts.iter().filter(|p| p.contains(tag)).count();
    let kinds = [("_mr1_", "ambient_malebody"), ("_fr1_", "ambient_femalebody"), ("_mb1_", "ambient_malebb"), ("_fb1_", "ambient_femalebb"), ("_mx1_", "ambient_malexxl"), ("_fx1_", "ambient_femalexxl"), ("_kr1_", "ambient_kidbody")];
    if let Some(k) = kinds.iter().filter(|k| count(k.0) > 0).max_by_key(|k| count(k.0)) {
        out.push(k.1.to_string());
    } else if name.contains("_f_") {
        out.push("ambient_femalebody".into());
    } else if name.contains("_m_") && !name.starts_with("cr") {
        out.push("ambient_malebody".into());
    }
    out
}

/// The parts of an outfit as drawables with their colours, on the skeleton of the character, at the place the game gives them on
/// a body that stands still.
pub fn wear(ctx: &Ctx, game: &Path, racks: &Racks, w: &Wardrobe, who: &str, parts: &[Part], stores: &mut nyxara_formats::stores::Stores) -> Result<Vec<model::Drawable>> {
    Ok(wear_as(ctx, game, racks, w, who, parts, hair::As::Ribbons, stores)?.0)
}

/// The same with the hair as something else. Hair that is to be lines is none of the drawables, but comes beside them.
#[allow(clippy::too_many_arguments)]
pub fn wear_as(ctx: &Ctx, game: &Path, racks: &Racks, w: &Wardrobe, who: &str, parts: &[Part], form: hair::As, stores: &mut nyxara_formats::stores::Stores) -> Result<(Vec<model::Drawable>, Vec<hair::Grown>)> {
    let (mut out, mut names, mut hair, mut under) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // most kits name a head that has no face of its own; whose it is, the eyes say
    let face = parts.iter().filter_map(|p| ctx.names.get(p.model)).find(|n| body(n) == Some(1)).map(|n| hash::name64(&n.replacen("_eyes", "", 1))).filter(|h| racks.parts.contains_key(h));
    // nobody is shown with nothing on
    let mut parts = parts.to_vec();
    let called: Vec<&str> = parts.iter().filter_map(|p| ctx.names.get(p.model)).collect();
    match cover::plain_clothes(&called) {
        Some(add) => parts.extend(add.iter().filter_map(|l| l.iter().map(|n| hash::name64(n)).find(|h| racks.parts.contains_key(h))).map(|model| w.plain(model))),
        None => parts.retain(|p| !matches!(ctx.names.get(p.model).and_then(body), Some(4 | 5))),
    }
    let hides = |p: &Part| (p.hides as usize).checked_sub(1).and_then(|n| w.covers.get(n)).map_or(&[][..], |c| c);
    let mut worn_by: Vec<cover::Worn> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let mut worn = (p.colour != 0 || p.preset != 0 || p.palette != 0).then_some(*p);
        let Some((mut a, mut e)) = racks.parts.get(&p.model).map(|x| (&x.0, &x.1)) else { continue };
        if let Some(own) = face.and_then(|h| racks.parts.get(&h)).filter(|_| ctx.name(e).contains("head_") && ctx.name(e).contains("_base_000")) {
            (a, e, worn) = (&own.0, &own.1, None);
        }
        // of what lies partly under something else there is often another model, which can be hidden region by region
        let partly = || parts.iter().enumerate().any(|(j, q)| j != i && p.layer != 0 && hides(q).iter().any(|c| c.0 == p.layer));
        if let Some(own) = ctx.name(e).rsplit_once("_full").filter(|_| partly()).and_then(|(stem, _)| racks.parts.get(&hash::name64(&format!("{stem}_cull_00")))) {
            (a, e) = (&own.0, &own.1);
        }
        let name = ctx.name(e);
        let Ok(d) = a.read(&ctx.exe, e) else { continue };
        let Ok(mut ds) = model::drawables(&d, e.first as usize) else { continue };
        ds.retain(|d| !model::is_stand_in_box(d));
        // hair, brows and lashes are a single triangle here: what is seen grows from strands
        if ds.iter().flat_map(|d| &d.geometries).map(|g| g.positions.len()).sum::<usize>() < 16 {
            under.push(p.under);
            hair.push((name, p.dye));
            continue;
        }
        // a watch or a ring that hangs on a bone of the game's choice lies between the feet here
        if name.contains("watch") || name.contains("badge") || name.contains("tagname") {
            ds.retain(|d| d.geometries.iter().any(|g| !g.joints.is_empty()));
        }
        surface::finish(ctx, game, &mut ds, &d, e.first as usize, &name, worn, stores);
        worn_by.extend(ds.iter().map(|_| cover::Worn { part: i, layer: p.layer, hides: hides(p) }));
        out.extend(ds.into_iter().map(|d| model::Drawable { name: looks::plain(&name), ..d }));
        names.push(name);
    }
    nyxara_core::error::ensure!(!out.is_empty(), "none of its parts is in this game folder");
    let told = cover::leave_out(&mut out, &worn_by);
    cover::hide(&mut out, &told);
    cover::bury(&mut out);
    let bones = frames(who, &names).iter().find_map(|n| racks.bones(ctx, n));
    out.retain_mut(|d| hang(d, bones.as_deref().unwrap_or_default()));
    let bare = |ds: Vec<model::Drawable>| ds.into_iter().map(|d| { let n = d.name.clone(); still(d, &n) }).collect();
    // a head is 11 cm from its top to its middle
    let middle = out.iter().find(|d| d.name.contains("head_") && !d.name.contains("_eyes")).and_then(|d| {
        let all = || d.geometries.iter().flat_map(|g| &g.positions);
        let ends = |k: usize| all().fold((f32::INFINITY, f32::NEG_INFINITY), |a, p| (a.0.min(p[k]), a.1.max(p[k])));
        let (x, y, z) = (ends(0), ends(1), ends(2));
        z.0.is_finite().then(|| [(x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0, z.1 - 0.11])
    });
    let most = hair.iter().find(|h| h.1 != 0 && hair_of(&h.0) == Some(0)).map_or(0, |h| h.1);
    let plain = |n: &str| hair::Dye::plain(if is_fur(n) { [1.0; 3] } else if n.contains("lashes") { [0.09, 0.075, 0.07] } else { [0.17, 0.115, 0.08] });
    // the skin under the hair
    let painted = roots::Roots::of(ctx, game);
    let coats: Vec<roots::Coat> = hair.iter().zip(&under).filter(|(h, _)| !is_fur(&h.0)).flat_map(|((n, dye), &set)| {
        let own = if racks.dyes.contains_key(dye) || n.contains("lashes") { *dye } else { most };
        painted.under(set, n, own, racks.dyes.get(&own).unwrap_or(&plain(n)))
    }).collect();
    let tone = roots::tone(&out, stores);
    for d in out.iter_mut().filter(|d| d.name.contains("head_") && !d.name.contains("_eyes")) {
        let own: Vec<roots::Coat> = coats.iter().filter(|c| c.0.place == roots::HEAD).copied().collect();
        roots::paint(d, &own, tone, stores);
    }
    let cap = middle.and_then(|m| hair::Cap::of(out.iter().filter(|d| on_head(&d.name)).flat_map(|d| &d.geometries), m));
    let grown = |held: Option<hair::Held>| hair.par_iter().filter(|h| !h.0.starts_with("bodyhair") && !h.0.starts_with("leghair") && !h.0.starts_with("armpit")).filter_map(|(n, dye)| {
        let dye = if n.contains("lashes") { None } else { racks.dyes.get(dye).or_else(|| racks.dyes.get(&most).filter(|_| !is_fur(n))) };
        hair::grow(&looks::plain(n), &racks.strands(ctx, n), middle, dye.unwrap_or(&plain(n)), held.as_ref(), cap.as_ref(), form == hair::As::Hairs)
    }).collect::<Vec<_>>();
    let Some(bones) = bones else {
        let mut all: Vec<_> = bare(out);
        let hairs = finished(grown(None), form, &mut all, stores)?;
        return Ok((all, hairs));
    };
    let again: Vec<model::Drawable> = out.iter().map(|d| d.clone()).collect();
    let Ok(mut all) = model::join(bones, out) else {
        let mut all: Vec<_> = bare(again);
        let hairs = finished(grown(None), form, &mut all, stores)?;
        return Ok((all, hairs));
    };
    let places: HashMap<u32, u16> = all.first().map_or(HashMap::new(), |d| d.bones.iter().enumerate().map(|(i, b)| (b.hash, i as u16)).collect());
    let bone = |h: u32| places.get(&h).copied();
    let held = bone(model::FACE_ROOT.1).map(|head| hair::Held { bone: &bone, head });
    let mut grown = grown(held);
    stores.ready(&all);
    // fur is as the coat under it, unless its item names a dye
    let undyed: Vec<String> = hair.iter().filter(|h| is_fur(&h.0) && !racks.dyes.contains_key(&h.1)).map(|h| looks::plain(&h.0)).collect();
    if !undyed.is_empty() {
        let coats: Vec<_> = all.iter().filter(|d| !d.name.contains("_eye") && !d.name.contains("_teeth")).flat_map(|d| d.geometries.iter().map(move |g| (g, d.diffuse.get(g.shader).copied().flatten()))).collect();
        let mut pictures = HashMap::new();
        for h in coats.iter().filter_map(|c| c.1) {
            pictures.entry(h).or_insert_with(|| stores.png(h).and_then(|p| nyxara_formats::picture::Picture::read(&p).ok()).map(|i| (i.width, i.height, i.rgba())));
        }
        let skin: Vec<_> = coats.iter().filter_map(|(g, h)| pictures.get(&(*h)?)?.as_ref().map(|p| (*g, (p.0, p.1, p.2.as_slice())))).collect();
        hair::coat(grown.iter_mut().filter(|part| undyed.contains(&part.name)).flat_map(|part| &mut part.hairs), &skin);
    }
    let hairs = finished(grown, form, &mut all, stores)?;
    Ok((all, hairs))
}

/// Puts hair that has grown on a character. What is to stay lines is given back.
fn finished(grown: Vec<hair::Grown>, form: hair::As, all: &mut Vec<model::Drawable>, stores: &mut nyxara_formats::stores::Stores) -> Result<Vec<hair::Grown>> {
    match form {
        hair::As::Hairs => return Ok(grown),
        hair::As::Ribbons => all.extend(grown.iter().map(hair::ribbons)),
        hair::As::Cards => for part in &grown {
            let sheets = hair::cards::pictures(&part.name)?;
            let hashes = [sheets[0].0, sheets[1].0];
            for (hash, picture) in sheets { stores.make(hash, picture); }
            all.push(hair::cards::cards(part, hashes));
        },
    }
    Ok(Vec::new())
}

/// Whether strands are an animal's fur.
fn is_fur(name: &str) -> bool {
    name.contains("_fur_")
}

/// Hangs a watch on the left wrist of the skeleton `body`. It is modelled around the skeleton's `Watch_Root`, which is between
/// the feet, and has a bone of its own (`Watch_L_Wrist`) that says where its middle belongs, seen from the body's
/// `RB_L_Wrist01`. Whether it is no watch or hangs now.
fn hang(d: &mut model::Drawable, body: &[model::Bone]) -> bool {
    const WRIST: u32 = surface::id("rb_l_wrist01");
    let Some(own) = d.bones.iter().find(|b| b.name.eq_ignore_ascii_case("watch_l_wrist")).map(|b| b.inverse_bind) else { return true };
    let of = |hash: u32| body.iter().find(|b| b.hash == hash).map(|b| b.inverse_bind);
    let (Some(wrist), Some(root)) = (of(WRIST), of(surface::id("watch_root"))) else { return false };
    let there = |m: &[f32; 16], v: [f32; 3], moves: bool| [0, 1, 2].map(|k| (0..3).map(|c| m[c * 4 + k] * v[c]).sum::<f32>() + if moves { m[12 + k] } else { 0.0 });
    if d.geometries.iter().flat_map(|g| &g.positions).any(|p| there(&root, *p, true).iter().any(|v| v.abs() > 0.25)) {
        return true;
    }
    // the way back through a matrix that only turns and moves
    let back = |m: &[f32; 16], v: [f32; 3], moves: bool| {
        let v = [0, 1, 2].map(|k| v[k] - if moves { m[12 + k] } else { 0.0 });
        [0, 1, 2].map(|k| (0..3).map(|c| m[k * 4 + c] * v[c]).sum::<f32>())
    };
    d.bones.push(model::Bone { name: String::new(), hash: WRIST, parent: None, under: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], inverse_bind: wrist });
    let to = d.bones.len() as u16 - 1;
    for g in &mut d.geometries {
        g.positions.iter_mut().for_each(|p| *p = back(&wrist, back(&own, there(&root, *p, true), true), true));
        g.normals.iter_mut().for_each(|n| *n = back(&wrist, back(&own, there(&root, *n, false), false), false));
        g.joints.iter_mut().for_each(|j| *j = [to, 0, 0, 0, 0, 0, 0, 0]);
        g.weights.iter_mut().for_each(|w| *w = [255, 0, 0, 0, 0, 0, 0, 0]);
    }
    true
}

/// A garment on the bare body of its cut, with a plain head.
/// `preset` is one of the garment's colourways (`surface::colourways`); 0 shows it as its own pictures do.
pub fn try_on(ctx: &Ctx, game: &Path, racks: &Racks, w: &Wardrobe, name: &str, preset: u32, stores: &mut nyxara_formats::stores::Stores) -> Result<Vec<model::Drawable>> {
    let cut = name.split('_').nth(1).context("this is not a garment")?;
    let part = |n: &str| w.plain(hash::name64(n));
    let own = if preset == 0 { part(name) } else { Part { colour: surface::CHOSEN, preset, ..part(name) } };
    nyxara_core::error::ensure!(racks.parts.contains_key(&own.model), "this garment is not in the game's wardrobe");
    wear(ctx, game, racks, w, "", &[own, part(&format!("head_{cut}_base_000_m_full")), part(&format!("hand_{cut}_000_nude_cull")), part(&format!("feet_{cut}_000_nude_cull"))], stores)
}

/// A drawable without its bones: it stays as it was modelled.
pub fn still(mut d: model::Drawable, name: &str) -> model::Drawable {
    d.bones.clear();
    for g in &mut d.geometries {
        g.joints.clear();
        g.weights.clear();
    }
    d.name = looks::plain(name);
    d
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::wardrobe::*;

    #[test]
    fn clothes_get_the_head_that_is_listed_apart() {
        let p = |model| Part { model, ..Default::default() };
        let name = |n: u64| Some(["head_mr1_a", "head_mr1_a_eyes_full", "hand_mr1_000", "feet_mr1_000", "tshirt_mr1", "shoes_mr1", "head_mr1_b"][n as usize]);
        let l = looks("cs_x", &[vec![p(2), p(3)], vec![p(4), p(5)], vec![p(0), p(1)], vec![p(6), p(4)]], name);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], [4, 5, 0, 1, 2, 3].map(p));
        assert_eq!(l[1], [6, 4, 1, 2, 3].map(p));
        // two outfits that differ only in what they hide are one look
        let hides = Part { hides: 4, layer: 9, ..p(4) };
        assert_eq!(looks("cs_x", &[vec![p(4), p(5)], vec![hides, p(5)]], name), [vec![p(4), p(5)]]);
    }

    #[test]
    fn arms_for_ones_own_eyes_are_not_for_others() {
        let p = |model| Part { model, ..Default::default() };
        let name = |n: u64| Some(["hand_mr1_000_nude_cull_fp", "hand_mr1_000_nude_cull", "tshirt_mr1", "shoes_mr1"][n as usize]);
        assert_eq!(looks("player_x", &[vec![p(0), p(1)], vec![p(2), p(3)]], name), [vec![p(2), p(3), p(1)]]);
    }

    #[test]
    fn hair_is_kept_in_every_outfit_of_who_has_one_kind() {
        let p = |model| Part { model, ..Default::default() };
        let name = |n: u64| Some(["cs_x_hairbob_fr1_000", "dress_fr1", "shoes_fr1", "hatsun_fr1", "hairflow_fr1_001", "beardfull_mr1_000"][n as usize]);
        let l = looks("cs_x", &[vec![p(1), p(0)], vec![p(2)], vec![p(3)]], name);
        assert_eq!(l, [vec![p(1), p(0)], vec![p(2), p(0)], vec![p(3)]]);
        // two kinds: without hair is bald; the only beard stays
        let l = looks("a_x", &[vec![p(1), p(0)], vec![p(1), p(4), p(5)], vec![p(2)]], name);
        assert_eq!(l[2], [p(2), p(5)]);
        assert_eq!((hair_of("hairaccsband_fr1_000"), hair_of("cs_ali_hairdreadlocks_fr1"), on_head("hatcapcasual_mr1"), on_head("shoes")), (None, Some(0), true, false));
    }

    #[test]
    fn a_watch_is_on_the_wrist() {
        let bone = |name: &str, m: [f32; 16]| model::Bone { name: name.into(), hash: hash::joaat(name), parent: None, under: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], inverse_bind: m };
        // the wrist is at (0.5, 0, 1) and turned a quarter about z: its x is the body's y. The watch is 2 cm further along it
        let wrist = [0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, -1.0, 1.0];
        let own = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.02, 0.0, 0.0, 0.0];
        let feet = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0];
        let g = model::Geometry { positions: vec![[0.0, 0.0, -1.0], [0.1, 0.0, -1.0]], normals: vec![[1.0, 0.0, 0.0]; 2], joints: vec![[0; 8]; 2], weights: vec![[255, 0, 0, 0, 0, 0, 0, 0]; 2], ..Default::default() };
        let mut d = model::Drawable { geometries: vec![g], diffuse: Vec::new(), bump: Vec::new(), shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: Vec::new(), bones: vec![bone("Watch_L_Wrist", own)], name: String::new(), ..Default::default() };
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        assert!(!hang(&mut d.clone(), &[]), "nowhere to hang it");
        assert!(hang(&mut d, &[bone("Watch_Root", feet), bone("RB_L_Wrist01", wrist)]));
        let g = &d.geometries[0];
        assert!(near(g.positions[0], [0.5, 0.02, 1.0]) && near(g.positions[1], [0.5, 0.12, 1.0]) && near(g.normals[0], [0.0, 1.0, 0.0]), "{:?}", g.positions);
        assert_eq!(d.bones[g.joints[1][0] as usize].hash, hash::joaat("RB_L_Wrist01"));
        let mut shirt = model::Drawable { bones: vec![bone("SKEL_Hand", own)], ..d.clone() };
        assert!(hang(&mut shirt, &[]) && shirt.geometries[0].positions == d.geometries[0].positions);
    }

    #[test]
    fn a_skeleton_follows_the_cut_of_the_clothes() {
        let parts = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(frames("cs_nate", &parts(&["head_mr1_a", "top_mr1_b", "bag_fr1_c"])), ["cs_nate", "ambient_malebody"]);
        assert_eq!(frames("crm_dog_boxer_m_01", &[]), ["crm_dog_boxer_m_01", "crm_dog_boxer_m_00"]);
        assert_eq!(frames("a_f_x_old", &[]).last().unwrap(), "ambient_femalebody");
    }

    #[test]
    fn what_is_kept_reads_back() {
        let p = Part { model: u64::MAX - 1, colour: 2, preset: 3, dye: 4, palette: 5, rows: [6, 7, 8], under: 9, layer: u32::MAX, hides: 1 };
        let w = Wardrobe { people: vec![("a_f_x".into(), vec![vec![p]])], parts: HashMap::from([(p.model, p)]), covers: vec![vec![(7, [255; 32])]] };
        let back = Wardrobe::from(&serde_json::from_slice(&serde_json::to_vec(&w.value("1")).unwrap()).unwrap()).unwrap();
        assert_eq!((back.people, back.parts, back.covers), (w.people, w.parts, w.covers));
    }
}
