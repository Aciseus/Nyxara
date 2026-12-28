//! The things a map file (`.zmap`) places, to look at and change: where each stands, how it is turned and sized, and
//! which model it is (`places.rs` reads the same records for the whole map). A change comes back as the file's XML
//! (`pso::to_xml`), which a mod carries as `<entry>.zmap.xml` and `mod pack` writes into the entry (`pso::apply`):
//!
//! - a thing moved, turned, sized or given another model: its values written into its record, in place;
//! - a thing copied: its item in the XML given again at the end of its array (things are known by their index), with the
//!   copy's values, and the array's `n` raised by one;
//! - a thing taken out: moved far below the map and drawn from no distance, since the arrays of things cannot lose an
//!   item (`pso::apply` refuses it).
//!
//! An entity record: the model's name64 at +0x08, its rotation at +0x10 (x, y, z, w, stored turned the other way),
//! its place at +0x38, joaat of the model's name at +0x44, its scale across and up at +0x54 and +0x58, how far it is
//! drawn at +0x60.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash;
use nyxara_formats::places::{entity, ENTITY};
use nyxara_formats::pso::{self, Layout};

/// One thing of a map file, in the order of its records.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Where its record starts in the decoded entry.
    pub at: usize,
    pub model: u64,
    pub name: u32,
    pub pos: [f32; 3],
    /// As the game turns it (x, y, z, w).
    pub rot: [f32; 4],
    pub scale: [f32; 2],
    pub reach: f32,
    pub ok: bool,
}

/// What to do to one thing (by its number in `things`): the values that are given change.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub i: usize,
    pub pos: Option<[f32; 3]>,
    pub rot: Option<[f32; 4]>,
    pub scale: Option<[f32; 2]>,
    pub model: Option<String>,
    pub reach: Option<f32>,
    /// Add a copy of the thing, with the values given, and leave the thing as it is.
    pub copy: bool,
    pub delete: bool,
}

/// The things a map file places, in the order of its records (every record, so that the numbers meet the items of
/// the XML); none for a map file that places nothing. A record whose values do not read as a placement (`places.rs`
/// checks them) has `ok` false.
pub fn things(d: &[u8], virt: usize) -> Result<Vec<Thing>> {
    let l = Layout::any(d, virt)?;
    let start = d.as_ptr() as usize;
    let f = |r: &[u8], o: usize| r.get(o..o + 4).map_or(0.0, |b| f32::from_le_bytes(b.try_into().unwrap()));
    Ok(l.records(ENTITY)
        .map(|r| {
            let at = r.as_ptr() as usize - start;
            match entity(&l, ENTITY, r) {
                Some(p) => Thing { at, model: p.model, name: p.name, pos: p.pos, rot: p.rot, scale: p.scale, reach: p.reach, ok: true },
                None => Thing {
                    at,
                    model: r.get(8..16).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap())),
                    name: r.get(0x44..0x48).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap())),
                    pos: [f(r, 0x38), f(r, 0x3C), f(r, 0x40)],
                    rot: [-f(r, 0x10), -f(r, 0x14), -f(r, 0x18), f(r, 0x1C)],
                    scale: [f(r, 0x54), f(r, 0x58)],
                    reach: f(r, 0x60),
                    ok: false,
                },
            }
        })
        .collect())
}

fn put(d: &mut [u8], at: usize, v: &[f32]) {
    for (k, x) in v.iter().enumerate() {
        d[at + 4 * k..at + 4 * k + 4].copy_from_slice(&x.to_le_bytes());
    }
}

/// `c`'s values written into the record of `t`.
fn write(d: &mut [u8], t: &Thing, c: &Change) -> Result<()> {
    ensure!(t.at + 0x68 <= d.len(), "a thing's record runs past the file");
    if let Some(p) = c.pos {
        ensure!(p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0), "a place must be within 100,000 of the middle of the map");
        put(d, t.at + 0x38, &p);
    }
    if let Some(q) = c.rot {
        let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        ensure!(n > 1e-6 && n.is_finite(), "a rotation must have a length");
        // stored turned the other way
        put(d, t.at + 0x10, &[-q[0] / n, -q[1] / n, -q[2] / n, q[3] / n]);
    }
    if let Some(s) = c.scale {
        ensure!(s.iter().all(|v| (0.001..=100.0).contains(v)), "a scale must be from 0.001 to 100");
        put(d, t.at + 0x54, &s);
    }
    if let Some(r) = c.reach {
        ensure!((0.0..=50_000.0).contains(&r), "how far a thing is drawn must be from 0 to 50,000");
        put(d, t.at + 0x60, &[r]);
    }
    if let Some(m) = &c.model {
        let m = m.trim();
        ensure!(!m.is_empty() && m.len() < 128 && m.bytes().all(|b| b.is_ascii_graphic()), "a model is named by its name, without spaces");
        d[t.at + 0x08..t.at + 0x10].copy_from_slice(&hash::name64(m).to_le_bytes());
        d[t.at + 0x44..t.at + 0x48].copy_from_slice(&hash::joaat(m).to_le_bytes());
    }
    Ok(())
}

/// Where each entity's item lies in `xml`, in order: (start of its first line, end of its last line).
fn items(xml: &str) -> Vec<(usize, usize)> {
    let open = format!("<Item type=\"_0x{ENTITY:08X}\"");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = xml[from..].find(&open) {
        let at = from + k;
        let line = xml[..at].rfind('\n').map_or(0, |n| n + 1);
        let indent = &xml[line..at];
        let close = format!("\n{indent}</Item>\n");
        let Some(e) = xml[at..].find(&close) else { break };
        let end = at + e + close.len();
        out.push((line, end));
        from = end;
    }
    out
}

/// The line that opens the array an item is in (`<name n="3">`), by its place in `xml`.
fn array_of(xml: &str, item: usize) -> Option<usize> {
    let indent = xml[item..].len() - xml[item..].trim_start_matches(' ').len();
    let want = " ".repeat(indent.checked_sub(2)?);
    let mut end = item;
    while end > 0 {
        let line = xml[..end - 1].rfind('\n').map_or(0, |n| n + 1);
        let text = &xml[line..end - 1];
        if text.starts_with(&want) && !text[want.len()..].starts_with(' ') && text.contains(" n=\"") {
            return Some(line);
        }
        end = line;
    }
    None
}

/// The map file `d` with `changes` made, as its XML (with no names: `pso::apply` reads it so), checked by writing it.
pub fn edit(d: &[u8], virt: u64, changes: &[Change]) -> Result<String> {
    let list = things(d, virt as usize)?;
    let thing = |c: &Change| list.get(c.i).with_context(|| format!("this map file has no thing {}", c.i + 1));
    let mut base = d.to_vec();
    for c in changes.iter().filter(|c| !c.copy) {
        // taken out of sight: the arrays of things cannot lose an item
        let c = if c.delete { &Change { i: c.i, pos: Some([thing(c)?.pos[0], thing(c)?.pos[1], -5000.0]), reach: Some(1.0), ..Default::default() } } else { c };
        write(&mut base, thing(c)?, c)?;
    }
    let mut xml = pso::to_xml(&base, virt, &pso::no_words)?.context("this map file does not convert to XML")?;
    let spans = items(&xml);
    if spans.len() != list.len() {
        bail!("this map file lays out its things in a way that is not known ({} records, {} in its XML)", list.len(), spans.len());
    }
    // copies: each made from the file with the copy's values in the thing's record, its item taken from that XML
    let mut extra: Vec<(usize, String)> = Vec::new();
    for c in changes.iter().filter(|c| c.copy) {
        let mut tmp = base.clone();
        write(&mut tmp, thing(c)?, c)?;
        let x = pso::to_xml(&tmp, virt, &pso::no_words)?.context("this map file does not convert to XML")?;
        let s = items(&x);
        let (a, b) = *s.get(c.i).context("the copy's item is missing")?;
        extra.push((c.i, x[a..b].replace(" delete=\"1\"", "")));
    }
    ensure!(!changes.iter().any(|c| c.copy && c.delete), "a thing that is taken out cannot also be copied");
    // copies go at the end of their array: an item's place is its index (LOD parents refer to things by it), and the
    // writer pairs the items of the XML with the file's by place. The arrays are taken from the last back, so that the
    // places before stay as they are.
    let arrays: Vec<usize> = spans.iter().map(|&(a, _)| array_of(&xml, a).context("the array of a thing is not found")).collect::<Result<_>>()?;
    let mut ends: Vec<(usize, usize, usize)> = Vec::new(); // (array line, end of its last item, copies)
    for (i, &(_, b)) in spans.iter().enumerate() {
        let arr = arrays[i];
        let more = extra.iter().filter(|e| e.0 == i).count();
        match ends.iter_mut().find(|g| g.0 == arr) {
            Some(g) => {
                g.1 = g.1.max(b);
                g.2 += more;
            }
            None => ends.push((arr, b, more)),
        }
    }
    ends.sort();
    for &(arr, end, more) in ends.iter().rev().filter(|g| g.2 > 0) {
        let copies: String = extra.iter().filter(|e| arrays[e.0] == arr).map(|e| e.1.as_str()).collect();
        xml.insert_str(end, &copies);
        let line_end = arr + xml[arr..].find('\n').unwrap_or(xml.len() - arr);
        let k = arr + xml[arr..line_end].find(" n=\"").context("an array without n")? + 4;
        let e = k + xml[k..].find('"').context("an array's n is not closed")?;
        let n: usize = xml[k..e].parse().context("an array's n is not a number")?;
        xml.replace_range(k..e, &(n + more).to_string());
    }
    // it must write: what a mod with it would do
    if let Err(e) = pso::apply(d, virt, &xml) {
        // the writer makes a new item from the array's last one: a copy must have its shape (extensions and the like)
        let copies = changes.iter().any(|c| c.copy);
        if copies && e.is::<pso::Unlike>() {
            bail!("this thing cannot be copied yet: it carries data of its own (extensions such as lights or doors) that the last thing of the file does not; copy a plainer one");
        }
        return Err(e.context("the changed map file does not write"));
    }
    Ok(xml)
}

/// A rotation round the up axis only, from a heading in degrees (as the game turns things).
pub fn heading(deg: f32) -> [f32; 4] {
    let h = deg.to_radians() / 2.0;
    [0.0, 0.0, h.sin(), h.cos()]
}

#[cfg(test)]
mod tests {
    use nyxara_formats::world::mapedit::*;

    /// With NYXARA_GAME_DIR: in a map file of the city, a thing moved, one copied and one taken out come back as the XML
    /// of a file that writes, and the written file places them so.
    #[test]
    #[ignore = "reads the package: NYXARA_GAME_DIR=... cargo test --release -- --ignored --nocapture"]
    fn things_of_a_map_file_change() {
        let Some((dir, ctx)) = nyxara_core::testing::game() else { return };
        let (a, _) = ctx.open(&dir.join("levels.rpf/levels/americas/map/environment/island_01/city/downtown_north/dn_metadata.rpf").to_string_lossy()).unwrap();
        let mut tried = 0;
        for e in a.entries.iter().filter(|e| ctx.name(e).ends_with(".zmap")) {
            let d = a.read(&ctx.exe, e).unwrap();
            let Ok(list) = things(&d, e.first as usize) else { continue };
            if list.len() < 3 {
                continue;
            }
            let moved = [list[0].pos[0] + 1.0, list[0].pos[1], list[0].pos[2] + 2.0];
            // a thing with data of its own (extensions) cannot be copied yet: the first plain one is
            let found = (1..list.len()).filter(|&k| k != 2).find_map(|k| {
                let changes = [
                    Change { i: 0, pos: Some(moved), ..Default::default() },
                    Change { i: k, copy: true, pos: Some([10.0, 20.0, 30.0]), model: Some("prop_test_copy".into()), ..Default::default() },
                    Change { i: 2, delete: true, ..Default::default() },
                ];
                match edit(&d, e.first, &changes) {
                    Ok(xml) => Some(xml),
                    Err(err) if format!("{err:#}").contains("cannot be copied yet") => None,
                    Err(err) => panic!("{}: {err:#}", ctx.name(e)),
                }
            });
            let Some(xml) = found else { continue };
            let out = pso::apply(&d, e.first, &xml).unwrap();
            let virt = e.first + (out.len() as u64).saturating_sub(d.len() as u64);
            let after = things(&out, virt as usize).unwrap();
            assert_eq!(after.len(), list.len() + 1, "{}: one added", ctx.name(e));
            assert_eq!(after[0].pos, moved);
            assert!(after.iter().any(|t| t.pos == [10.0, 20.0, 30.0] && t.model == hash::name64("prop_test_copy")));
            assert_eq!(after[2].pos[2], -5000.0, "taken out of sight");
            tried += 1;
            if tried == 3 {
                break;
            }
        }
        assert!(tried > 0, "no map file with things was found");
    }

    #[test]
    fn a_heading_turns_round_the_up_axis() {
        let q = heading(90.0);
        assert!((q[2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && (q[3] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && q[0] == 0.0);
    }
}
