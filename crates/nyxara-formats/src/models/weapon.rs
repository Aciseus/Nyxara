//! Weapons are built of parts. A weapon's own model (`w_ar_vomfeuer_01_hi.zdr`) is a rough stand-in with a skeleton whose
//! points are named `WAP_<slot>` (`WAP_Receiver`); a part (`w_ar_vomfeuer_01_receiver_01_hi.zft`) has its root bone named
//! `AAP_<slot>` at its own origin and points of its own for the parts that sit on it (`WAP_Barrel`, `WAP_Stock`,
//! `WAP_HandGuard`, ...). The weapon as the game first shows it has, on every point, the first part of that slot (`_01`).
//! Found by reading the skeletons of the weapons in `data.rpf/models/weapons.rpf`: every part's root lies on a point of
//! the same name, with no offset of its own.
//!
//! Here the parts are put together into one model: each part's shapes moved to where its point is, and no longer
//! following bones. Somebody can want other parts than the first ones, and none on a point. Attachments that several weapons
//! share (`w_at_*`: sights, lights, suppressors) are only there if they are wanted. Their slots are not always called like the
//! point they sit on: `POINTS` says where those go.

use nyxara_formats::model::{Bone, Drawable};

type Pose = ([f32; 4], [f32; 3]);
const SAME: Pose = ([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
/// How deep parts sit on parts (receiver, handguard, front grip, ...): more is a loop.
const DEEPEST: usize = 6;
/// The points that a slot's part can sit on if there is none with the slot's own name, the best one first.
const POINTS: [(&str, &[&str]); 13] = [
    ("suppressor", &["muzzle", "barrel"]),
    ("muzzle", &["suppressor"]),
    ("optic", &["rail_optics", "rail_top"]),
    ("ironsights", &["rail_optics", "ironsight"]),
    ("rail_bottom", &["rail_front_bot"]),
    ("angled", &["rail_adaptor_bot_01", "frontgrip"]),
    ("vert", &["rail_adaptor_bot_01", "frontgrip"]),
    ("front", &["rail_adaptor_bot_01", "frontgrip"]),
    ("foregrip", &["rail_adaptor_bot_01", "frontgrip"]),
    ("flashlight", &["rail_adaptor_side_01"]),
    ("magazine", &["mag"]),
    ("follower", &["wpn_loc_follower_01"]),
    ("ammo", &["wpn_loc_ammo_01"]),
];

/// A part that somebody wants in a slot: its model without the ending, or none to leave the slot empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub slot: String,
    pub model: Option<String>,
}

/// A weapon put together.
#[derive(Default)]
pub struct Built {
    pub drawables: Vec<Drawable>,
    /// The slot and the model of each part, in the order of the drawables.
    pub parts: Vec<(String, String)>,
    /// The slots of wished parts that are not on it, because the part or a point for it is missing.
    pub missing: Vec<String>,
}

fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let p = qmul(qmul(q, [v[0], v[1], v[2], 0.0]), [-q[0], -q[1], -q[2], q[3]]);
    [p[0], p[1], p[2]]
}

/// `inner` (a pose in the space of `outer`) in the space `outer` lies in.
fn then(outer: Pose, inner: Pose) -> Pose {
    let t = rotate(outer.0, inner.1);
    (qmul(outer.0, inner.0), [t[0] + outer.1[0], t[1] + outer.1[1], t[2] + outer.1[2]])
}

/// Where a bone lies in its model's space.
fn pose(bones: &[Bone], i: usize) -> Pose {
    let mut at = SAME;
    let mut k = Some(i);
    for _ in 0..bones.len() {
        let Some(b) = k.and_then(|k| bones.get(k)) else { break };
        let n = b.rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
        let q = if n > 1e-6 { b.rotation.map(|v| v / n) } else { SAME.0 };
        at = then((q, b.translation), at);
        k = b.parent;
    }
    at
}

/// The points of a model's skeleton that parts sit on: the slot, lower case (`WAP_HandGuard`: `handguard`), and where.
pub fn points(ds: &[Drawable]) -> Vec<(String, Pose)> {
    let mut out: Vec<(String, Pose)> = Vec::new();
    for d in ds {
        for (i, b) in d.bones.iter().enumerate() {
            let Some(slot) = b.name.strip_prefix("WAP_").filter(|s| !s.is_empty()) else { continue };
            let slot = slot.to_ascii_lowercase();
            if !out.iter().any(|o| o.0 == slot) {
                out.push((slot, pose(&d.bones, i)));
            }
        }
    }
    out
}

/// Whether a model is a weapon's own (it has points, and is no part: a part's root is an `AAP_` bone).
pub fn is_whole(ds: &[Drawable]) -> bool {
    let names = || ds.iter().flat_map(|d| &d.bones).map(|b| b.name.as_str());
    names().any(|n| n.starts_with("WAP_")) && !names().any(|n| n.starts_with("AAP_"))
}

/// `w_ar_vomfeuer_01_hi.zdr` -> (`w_ar_vomfeuer_01`, `_hi`).
pub fn stem(name: &str) -> (&str, &str) {
    let base = name.rsplit('/').next().unwrap_or(name);
    let base = base.split('.').next().unwrap_or(base);
    for level in ["_hi", "_mid"] {
        if let Some(s) = base.strip_suffix(level) {
            return (s, level);
        }
    }
    (base, "")
}

fn moved(mut d: Drawable, at: Pose) -> Drawable {
    for g in &mut d.geometries {
        for p in &mut g.positions {
            let r = rotate(at.0, *p);
            *p = [r[0] + at.1[0], r[1] + at.1[1], r[2] + at.1[2]];
        }
        for n in &mut g.normals {
            *n = rotate(at.0, *n);
        }
        g.joints.clear();
        g.weights.clear();
    }
    d.bones.clear();
    d
}

/// Points that are not for parts by default, but on which wished ones can sit (`Wpn_LOC_Follower_01`).
fn places(ds: &[Drawable]) -> Vec<(String, Pose)> {
    let bones = ds.iter().flat_map(|d| d.bones.iter().enumerate().map(move |(i, bone)| (d, i, bone)));
    bones.filter(|(.., bone)| bone.name.to_ascii_lowercase().starts_with("wpn_loc_")).map(|(d, i, bone)| (bone.name.to_ascii_lowercase(), pose(&d.bones, i))).collect()
}

/// A point that waits for a part.
struct Open {
    name: String,
    at: Pose,
    depth: usize,
    /// Whether the slot's first part comes here if nobody wants another.
    usual: bool,
}

/// The weapon whose own model is `base` (`name`), with on each of its points the first part of that slot, and on those
/// parts theirs. `fetch` gives a part's drawables by its name without extension (`w_ar_vomfeuer_01_receiver_01_hi`),
/// with their textures and colours, or None when the weapon has no such part. The stand-in shape of the weapon's own
/// model is left out once any part is found; with none, `base` comes back as it was.
pub fn assemble(base: Vec<Drawable>, name: &str, fetch: impl FnMut(&str) -> Option<Vec<Drawable>>) -> Vec<Drawable> {
    let built = assemble_with(&base, name, &[], false, fetch);
    if built.drawables.is_empty() { base } else { built.drawables }
}

/// The same with the parts that somebody wants. `only` leaves all other slots empty.
pub fn assemble_with(base: &[Drawable], name: &str, wishes: &[Wish], only: bool, mut fetch: impl FnMut(&str) -> Option<Vec<Drawable>>) -> Built {
    let (stem, level) = stem(name);
    let mut fetch = |part: &str| {
        // the level asked for, else another one of the same part
        let part = self::stem(part).0;
        [level, "_hi", "_mid", ""].iter().find_map(|level| fetch(&format!("{part}{level}")))
    };
    let mut built = Built::default();
    let mut wishes: Vec<Wish> = wishes.iter().map(|wish| Wish { slot: wish.slot.to_ascii_lowercase(), model: wish.model.clone() }).collect();
    // for an empty slot nothing is looked for, neither under its own name nor under that of its point
    let empty: Vec<String> = wishes.iter().filter(|wish| wish.model.is_none()).map(|wish| wish.slot.clone()).collect();
    wishes.retain(|wish| wish.model.is_some());
    let others = |slot: &str| POINTS.iter().find(|point| point.0 == slot).map_or(&[][..], |point| point.1);
    let mut used: Vec<String> = Vec::new();
    let opened = |ds: &[Drawable], at: Pose, depth: usize| -> Vec<Open> {
        let usual = points(ds).into_iter().map(|point| (point, true));
        usual.chain(places(ds).into_iter().map(|point| (point, false))).map(|((name, here), usual)| Open { name, at: then(at, here), depth, usual }).rev().collect()
    };
    let mut open = opened(base, SAME, 0);
    // points that a wished part may still want, if its own does not come
    let mut later: Vec<Open> = Vec::new();
    loop {
        let (point, model, slot) = if let Some(point) = open.pop() {
            if used.contains(&point.name) || point.depth >= DEEPEST || empty.contains(&point.name) {
                continue;
            }
            if let Some(at) = wishes.iter().position(|wish| wish.slot == point.name) {
                let wish = wishes.remove(at);
                (point, wish.model.unwrap_or_default(), wish.slot)
            } else if !point.usual || wishes.iter().any(|wish| others(&wish.slot).contains(&&point.name[..])) {
                later.push(point);
                continue;
            } else if only {
                continue;
            } else {
                let (model, slot) = (format!("{stem}_{}_01", point.name), point.name.clone());
                (point, model, slot)
            }
        } else {
            later.retain(|point| !used.contains(&point.name));
            let place = |wish: &Wish| others(&wish.slot).iter().find_map(|name| later.iter().position(|point| point.name == *name));
            if let Some((wish, point)) = wishes.iter().enumerate().find_map(|(at, wish)| Some((at, place(wish)?))) {
                let (wish, point) = (wishes.remove(wish), later.remove(point));
                (point, wish.model.unwrap_or_default(), wish.slot)
            } else if later.iter().any(|point| point.usual) && !only {
                // nobody wants these any more
                wishes.retain(|wish| { built.missing.push(wish.slot.clone()); false });
                open = std::mem::take(&mut later).into_iter().filter(|point| point.usual).rev().collect();
                continue;
            } else {
                break;
            }
        };
        let wished = !model.starts_with(&format!("{stem}_{}_01", point.name));
        let Some(ds) = fetch(&model) else {
            if wished { built.missing.push(slot); }
            continue;
        };
        used.push(point.name);
        open.extend(opened(&ds, point.at, point.depth + 1));
        let part = self::stem(&model).0;
        built.parts.extend(ds.iter().map(|_| (slot.clone(), part.to_string())));
        // each part is called by its name in other programs too
        built.drawables.extend(ds.into_iter().map(|d| Drawable { name: part.to_string(), ..moved(d, point.at) }));
    }
    built.missing.extend(wishes.into_iter().map(|wish| wish.slot));
    built
}

/// What can be in each slot of a weapon, from the names of the files beside it: `w_ar_x_01_stock_02_hi` is for the slot `stock`
/// of `w_ar_x_01`. `known` are the parts by slots that the game's data has for it, such as sights that many weapons share.
pub fn slots<'a>(weapon: &str, files: impl IntoIterator<Item = &'a str>, known: &[(String, Vec<String>)]) -> Vec<(String, Vec<String>)> {
    let own = format!("{}_", stem(weapon).0);
    let mut slots: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut parts: Vec<&str> = files.into_iter().map(|file| stem(file).0).filter(|part| part.starts_with(&own)).collect();
    parts.sort_unstable();
    parts.dedup();
    for part in parts {
        // the number at the end can be left out, and there can be more behind it
        let rest = &part[own.len()..];
        let number = rest.split('_').position(|word| word.len() == 2 && word.bytes().all(|letter| letter.is_ascii_digit()));
        let slot = match number {
            Some(0) => continue,
            Some(at) => rest.split('_').take(at).collect::<Vec<_>>().join("_"),
            None => rest.to_string(),
        };
        slots.entry(slot).or_default().push(part.to_string());
    }
    for (slot, parts) in known {
        let slot = slots.entry(slot.to_ascii_lowercase()).or_default();
        for part in parts.iter().map(|part| stem(part).0.to_string()) {
            if !slot.contains(&part) { slot.push(part); }
        }
    }
    slots.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use nyxara_formats::model::Geometry;
    use nyxara_formats::models::weapon::*;

    fn bone(name: &str, parent: Option<usize>, t: [f32; 3], r: [f32; 4]) -> Bone {
        Bone { name: name.into(), hash: 0, parent, under: 0, translation: t, rotation: r, scale: [1.0; 3], inverse_bind: [0.0; 16] }
    }
    fn model(bones: Vec<Bone>, point: [f32; 3]) -> Drawable {
        let g = Geometry { positions: vec![point], uvs: None, normals: vec![[1.0, 0.0, 0.0]], indices: vec![0, 0, 0], shader: 0, joints: vec![[0; 8]], weights: vec![[255, 0, 0, 0, 0, 0, 0, 0]], ..Default::default() };
        Drawable { geometries: vec![g], diffuse: vec![None], bump: vec![None], shine: Vec::new(), clear: Vec::new(), finish: Vec::new(), more: Vec::new(), bones, name: String::new(), ..Default::default() }
    }

    /// A receiver on the weapon's point, a barrel on the receiver's (turned a quarter round the up axis): each part lands
    /// where its point is, the stand-in is left out, and nothing follows bones any more.
    #[test]
    fn parts_land_on_their_points() {
        let quarter = [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
        let base = model(vec![bone("Wpn_Root", None, [0.0; 3], SAME.0), bone("WAP_Receiver", Some(0), [1.0, 0.0, 0.0], SAME.0)], [9.0, 9.0, 9.0]);
        let receiver = model(vec![bone("AAP_Receiver", None, [0.0; 3], SAME.0), bone("WAP_Barrel", Some(0), [0.0, 2.0, 0.0], quarter)], [0.5, 0.0, 0.0]);
        let barrel = model(vec![bone("AAP_Barrel", None, [0.0; 3], SAME.0)], [1.0, 0.0, 0.0]);
        assert!(is_whole(std::slice::from_ref(&base)) && !is_whole(std::slice::from_ref(&receiver)));
        let mut asked = Vec::new();
        let got = assemble(vec![base.clone()], "models/w_ar_x_01_hi.zdr", |n| {
            asked.push(n.to_string());
            match n {
                "w_ar_x_01_receiver_01_hi" => Some(vec![receiver.clone()]),
                "w_ar_x_01_barrel_01_hi" => Some(vec![barrel.clone()]),
                _ => None,
            }
        });
        assert_eq!(got.len(), 2);
        let p = |d: &Drawable| d.geometries[0].positions[0].map(|v| (v * 1000.0).round() / 1000.0);
        assert_eq!(p(&got[0]), [1.5, 0.0, 0.0]);
        // the barrel's point (1, 0, 0) turned a quarter: (0, 1, 0), from the receiver's point (0, 2, 0), from (1, 0, 0)
        assert_eq!(p(&got[1]), [1.0, 3.0, 0.0]);
        assert!(got.iter().all(|d| d.bones.is_empty() && d.geometries.iter().all(|g| g.joints.is_empty())));
        assert!(asked.contains(&"w_ar_x_01_receiver_01_hi".to_string()));
        // a weapon of which no part is found is shown as it is
        assert_eq!(p(&assemble(vec![base], "w_ar_y_01.zdr", |_| None)[0]), [9.0, 9.0, 9.0]);
        assert_eq!(stem("data.rpf/models/weapons.rpf/w_pi_klose_01_mid.zft"), ("w_pi_klose_01", "_mid"));
    }

    fn at(x: f32) -> [f32; 3] {
        [x, 0.0, 0.0]
    }

    /// The weapon has a barrel with a muzzle on it, and a rail; sights and suppressors sit on points with other names.
    fn part(name: &str) -> Option<Vec<Drawable>> {
        let bones = |points: &[(&str, f32)]| points.iter().map(|(name, x)| bone(name, None, at(*x), SAME.0)).collect::<Vec<_>>();
        let points: &[(&str, f32)] = match name {
            "w_x_01_barrel_01_hi" => &[("WAP_Muzzle", 10.0)],
            "w_x_01_barrel_02_hi" => &[("WAP_Muzzle", 20.0), ("Wpn_LOC_Follower_01", 3.0)],
            "w_x_01_muzzle_01_hi" | "w_x_01_stock_01_hi" | "w_at_optic_dot_01" | "w_at_suppressor_01_hi" | "w_x_01_follower_01_hi" => &[],
            _ => return None,
        };
        Some(vec![model(bones(points), [0.0; 3])])
    }

    fn built(wishes: &[(&str, Option<&str>)], only: bool) -> (Vec<(String, f32)>, Vec<String>) {
        let base = model([("WAP_Barrel", 1.0), ("WAP_Stock", -1.0), ("WAP_Rail_Optics", 2.0)].map(|(name, x)| bone(name, None, at(x), SAME.0)).to_vec(), [9.0; 3]);
        let wishes: Vec<Wish> = wishes.iter().map(|(slot, model)| Wish { slot: slot.to_string(), model: model.map(str::to_string) }).collect();
        let built = assemble_with(&[base], "w_x_01_hi.zdr", &wishes, only, part);
        assert_eq!(built.parts.len(), built.drawables.len());
        (built.parts.into_iter().zip(&built.drawables).map(|(part, drawable)| (part.1, drawable.geometries[0].positions[0][0])).collect(), built.missing)
    }

    #[test]
    fn wished_parts_take_the_place_of_the_usual_ones() {
        let named = |list: &[(&str, f32)]| list.iter().map(|(name, x)| (name.to_string(), *x)).collect::<Vec<_>>();
        assert_eq!(built(&[], false), (named(&[("w_x_01_barrel_01", 1.0), ("w_x_01_muzzle_01", 11.0), ("w_x_01_stock_01", -1.0)]), vec![]));
        // what is on the barrel goes along with it; the suppressor is where the muzzle would be, and the follower on a place of its own
        let wishes = [("Barrel", Some("w_x_01_barrel_02")), ("suppressor", Some("w_at_suppressor_01")), ("optic", Some("w_at_optic_dot_01")), ("stock", None), ("follower", Some("w_x_01_follower_01"))];
        let mut got = built(&wishes, false);
        got.0.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got, (named(&[("w_at_optic_dot_01", 2.0), ("w_at_suppressor_01", 21.0), ("w_x_01_barrel_02", 21.0 - 20.0), ("w_x_01_follower_01", 4.0)]), vec![]));
        // a preset has its own parts and no others; what cannot be there is told
        assert_eq!(built(&[("barrel", Some("w_x_01_barrel_01")), ("bipod", Some("w_at_bipod_01")), ("optic", Some("w_at_optic_none_01"))], true), (named(&[("w_x_01_barrel_01", 1.0)]), vec!["optic".to_string(), "bipod".to_string()]));
        // if a wished part is not there, the usual one comes back only where nobody asked for that point
        assert_eq!(built(&[("bipod", Some("w_at_bipod_01"))], false).0.len(), 3);
    }

    #[test]
    fn slots_come_from_the_names_of_files() {
        let files = ["w_x_01.zdr", "w_x_01_hi.zdr", "w_x_01_stock_01_hi.zft", "w_x_01_stock_01.zft", "w_x_01_stock_02_mid.zft", "w_x_01_front_grip_01.zft", "w_x_01_strap.zft", "w_x_010_stock_01.zft", "w_x_01_02_hi.zft"];
        let known = [("Optic".to_string(), vec!["w_at_optic_dot_01".to_string()]), ("stock".to_string(), vec!["w_x_01_stock_02".to_string(), "w_x_01_stock_03".to_string()])];
        let slots = slots("w_x_01_hi.zdr", files, &known);
        let parts: Vec<(&str, usize)> = slots.iter().map(|(slot, parts)| (&slot[..], parts.len())).collect();
        assert_eq!(parts, [("front_grip", 1), ("optic", 1), ("stock", 3), ("strap", 1)]);
    }
}
