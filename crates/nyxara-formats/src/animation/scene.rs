//! What plays: the clips of a clip dictionary (`.zcd`), and from them the movement of a body.
//!
//! A dictionary has its name at +0x38 and its clips in a hash table (+0x48, buckets u32 at +0x50; entries of a key, the
//! clip at +8 and the next entry at +0x10). A clip: its name at +0x28 and its pieces, one after the other in time, at
//! +0x68 (count u16 +0x70; the whole length f32 +0x78). A piece is 24 bytes: its windows, their count (u16 +8) and its
//! length (f32 +0x10). Windows of one piece play together, each 0x38 bytes: the animation (null when it lies in another
//! file), its number (u32 +8), where in the animation it starts and ends (f32 +0x28 and +0x2C) and how fast it goes
//! (f32 +0x30). The other files are `<dictionary>-<n>.zad`, tables of animations made the same way.

use nyxara_core::error::{Context, Result};
use nyxara_core::resource::Cursor;
use nyxara_formats::clip::{self, Animation};
use nyxara_formats::model::{BoneMove, Move};
use std::collections::{HashMap, HashSet};

const BASE: u64 = 0x5000_0000;
/// The movement goes out at this many pictures a second.
const RATE: f32 = 30.0;

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}
fn u16_at(d: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize)
}
fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    u32_at(d, o).map(f32::from_bits).filter(|v| v.is_finite())
}
fn ptr(d: &[u8], o: usize) -> Option<usize> {
    let v = u64::from_le_bytes(d.get(o..o + 8)?.try_into().ok()?);
    (v > BASE && v < BASE + d.len() as u64).then(|| (v - BASE) as usize)
}
fn text(d: &[u8], o: usize) -> Option<String> {
    let s = d.get(o..)?;
    Some(String::from_utf8_lossy(&s[..s.iter().take(400).position(|b| *b == 0)?]).into_owned())
}

/// The keys and places of a dictionary's things.
fn table(d: &[u8]) -> Vec<(u32, usize)> {
    let mut out = Vec::new();
    let (Some(t), Some(n)) = (ptr(d, 0x48), u32_at(d, 0x50)) else { return out };
    for i in 0..(n as usize).min(1 << 16) {
        let mut e = ptr(d, t + 8 * i);
        while let Some(x) = e {
            if out.len() > 1 << 16 {
                return out; // a table that leads into itself
            }
            if let (Some(k), Some(at)) = (u32_at(d, x), ptr(d, x + 8)) {
                out.push((k, at));
            }
            e = ptr(d, x + 0x10);
        }
    }
    out
}

pub struct Window {
    here: Option<usize>,
    pub number: u32,
    start: f32,
    rate: f32,
}

pub struct Clip {
    pub name: String,
    pub length: f32,
    /// Pieces in the order of time: how long, and what plays in them.
    pub pieces: Vec<(f32, Vec<Window>)>,
}

pub fn clips(d: &[u8]) -> Vec<Clip> {
    let mut out: Vec<Clip> = table(d).into_iter().filter_map(|(_, c)| {
        let name = text(d, ptr(d, c + 0x28)?)?;
        let (list, n) = (ptr(d, c + 0x68)?, u16_at(d, c + 0x70)?);
        let pieces: Vec<_> = (0..n).filter_map(|i| {
            let g = list + 24 * i;
            let (at, k) = (ptr(d, g)?, u16_at(d, g + 8)?);
            let windows = (0..k).filter_map(|j| {
                let w = at + 0x38 * j;
                Some(Window { here: ptr(d, w), number: u32_at(d, w + 8)?, start: f32_at(d, w + 0x28)?, rate: f32_at(d, w + 0x30)? })
            }).collect();
            Some((f32_at(d, g + 0x10)?.clamp(0.0, 3600.0), windows))
        }).collect();
        let name = name.rsplit('/').next().unwrap_or(&name).trim_end_matches(".clip").to_string();
        Some(Clip { name, length: pieces.iter().map(|p| p.0).sum(), pieces })
    }).collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Animations by number, from the files beside a dictionary.
pub struct Beside(Vec<(Vec<u8>, HashMap<u32, usize>)>);

impl Beside {
    pub fn new(files: Vec<Vec<u8>>) -> Beside {
        Beside(files.into_iter().map(|d| {
            let t = table(&d).into_iter().collect();
            (d, t)
        }).collect())
    }
    fn tracks(&self, n: u32) -> Option<Vec<clip::Track>> {
        let (d, at) = self.0.iter().find_map(|(d, t)| Some((d, *t.get(&n)?)))?;
        clip::tracks(d, at + 0x10)
    }
    fn find(&self, n: u32) -> Option<Animation> {
        let (d, at) = self.0.iter().find_map(|(d, t)| Some((d, *t.get(&n)?)))?;
        clip::animation(d, at + 0x10).ok().flatten()
    }
}

/// What a clip is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moves {
    Person,
    Animal,
    /// Only the expression of a face.
    Face,
    Camera,
    /// A vehicle, a prop, a part of the world.
    Thing,
    Nothing,
}

impl Moves {
    pub fn name(self) -> &'static str {
        match self {
            Moves::Person => "person",
            Moves::Animal => "animal",
            Moves::Face => "face",
            Moves::Camera => "camera",
            Moves::Thing => "thing",
            Moves::Nothing => "",
        }
    }
}

/// The bones of the game's bodies: of people, and of each animal by the name of its skeleton.
#[derive(Default)]
pub struct Bodies {
    pub people: HashSet<u32>,
    pub animals: Vec<(String, HashSet<u32>)>,
}

/// How many of `bones` a body has, from 0 to 1.
fn share(bones: &HashSet<u32>, body: &HashSet<u32>) -> f32 {
    bones.intersection(body).count() as f32 / bones.len().max(1) as f32
}

impl Bodies {
    /// What moves by these tracks, and which bones. `creature`: the clip's place says that it is one for animals, which
    /// share the names of some bones with people.
    pub fn moves(&self, tracks: &[clip::Track], creature: bool) -> (Moves, HashSet<u32>) {
        let has = |kinds: &[u32]| tracks.iter().any(|track| kinds.contains(&track.kind));
        if has(&[VIEW]) {
            return (Moves::Camera, HashSet::new());
        }
        let bones: HashSet<u32> = tracks.iter().filter_map(|track| target(track, false)).map(|to| to.0).filter(|bone| *bone > VIEW_BONE).collect();
        let kind = if bones.is_empty() {
            match (has(&[EXPRESSION]), has(&[MOVER_PLACE, MOVER_TURN])) {
                (true, _) => Moves::Face,
                (_, true) => Moves::Thing,
                _ => Moves::Nothing,
            }
        } else {
            let person = share(&bones, &self.people);
            let animal = self.animals.iter().map(|animal| share(&bones, &animal.1)).fold(0.0, f32::max);
            match person.max(animal) {
                most if most < 0.7 => Moves::Thing,
                _ if animal > person + if creature { -0.05 } else { 0.05 } => Moves::Animal,
                _ => Moves::Person,
            }
        };
        (kind, bones)
    }

    /// The animals that have these bones, those first whose names are in `place`, the name of a dictionary:
    /// `gameplay@creatures@land@mammal@deer@…` is for the deer.
    pub fn animals(&self, bones: &HashSet<u32>, place: &str) -> Vec<&str> {
        let words: Vec<&str> = place.split(['@', '_', '.']).map(|word| if word == "cow" { "cattle" } else { word }).collect();
        // "gull" is in "seagull", and "turtle" in "boxturtle"
        let named = |part: &str| words.iter().any(|word| *word == part || part.len() > 3 && word.ends_with(part));
        let shares: Vec<f32> = self.animals.iter().map(|animal| share(bones, &animal.1)).collect();
        let most = shares.iter().copied().fold(0.0, f32::max);
        let mut found: Vec<(usize, &str)> = self.animals.iter().zip(shares).filter(|(_, share)| *share > most - 0.03).map(|((name, _), _)| {
            (name.split('_').skip(1).filter(|word| word.len() > 2 && named(word)).count(), name.as_str())
        }).collect();
        let best = found.iter().map(|animal| animal.0).max().unwrap_or(0);
        found.retain(|animal| animal.0 == best);
        found.into_iter().map(|animal| animal.1).collect()
    }
}

/// Each bone that a clip moves and what of it, and how many of its animations are not in the game.
pub fn tracks(d: &[u8], c: &Clip, beside: &Beside) -> (Vec<clip::Track>, u32) {
    let (mut all, mut lost, mut seen): (Vec<clip::Track>, u32, Vec<u32>) = Default::default();
    for w in c.pieces.iter().flat_map(|p| &p.1) {
        if seen.contains(&w.number) {
            continue;
        }
        seen.push(w.number);
        match w.here.and_then(|at| clip::tracks(d, at + 0x10)).or_else(|| beside.tracks(w.number)) {
            Some(tracks) => all.extend(tracks),
            None => lost += 1,
        }
    }
    all.sort_by_key(|t| (t.bone, t.kind));
    all.dedup_by_key(|t| (t.bone, t.kind));
    (all, lost)
}

/// The hashes of `moverabsoluterotation` and `moverabsolutetranslation`: where a body stands and which way it looks, from the
/// place where the clip or the scene is.
const MOVER_TURN: u32 = 0x103C_A38A;
const MOVER_PLACE: u32 = 0x7E58_C0A0;
/// `camerarotation`, and the place of a camera.
const CAMERA_TURN: u32 = 0xD9AD_1A74;
const CAMERA_PLACE: u32 = 0x6DDE_F121;
/// `facialtranslation`: how much of an expression is in a face. No bone moves by it.
const EXPRESSION: u32 = 0x364D_3BDB;
/// `camerafieldofview`: only cameras have this, how much they see from top to bottom, in degrees.
const VIEW: u32 = 0x4A5A_04F4;
/// The bones that have what is no bone's: where the body is (or the camera), and the first number of a camera's view.
const PLACE_BONE: u32 = 0;
const VIEW_BONE: u32 = 1;

/// Which bone a track goes to, and whether it turns it. None for what the pictures do not show.
fn target(track: &clip::Track, camera: bool) -> Option<(u32, bool)> {
    use nyxara_core::hash::joaat;
    match (track.kind, track.form, track.bone) {
        (MOVER_TURN, 0, 0) if !camera => Some((PLACE_BONE, true)),
        (MOVER_PLACE, 2, 0) if !camera => Some((PLACE_BONE, false)),
        (CAMERA_TURN, 0, 0) if camera => Some((PLACE_BONE, true)),
        (CAMERA_PLACE, 2, 0) if camera => Some((PLACE_BONE, false)),
        (VIEW, 4, 0) => Some((VIEW_BONE, false)),
        (clip::ROTATION | clip::TRANSLATION, _, 0) => None,
        (clip::ROTATION | clip::TRANSLATION, _, bone) if bone == joaat("oh_mover") => None,
        (clip::ROTATION, 0, bone) => Some((bone, true)),
        (clip::TRANSLATION, 2, bone) => Some((bone, false)),
        _ => None,
    }
}

/// `NXA1`, u32 pictures, f32 pictures a second, u32 bones, u32 pieces that were not found; then for each bone its number
/// (u32), what it has (u32: 1 turns, 2 moves), for every picture four i16 (the turn) and for every picture three f32 (its
/// place). The game's axes are turned to glTF's, as `convert` turns the bones. Bone 0 is where the whole body or camera is,
/// and the first number of bone 1's place how many degrees a camera sees.
pub fn motion(d: &[u8], names: &[&str], beside: &Beside) -> Result<Vec<u8>> {
    let all = clips(d);
    let list: Vec<&Clip> = names.iter().filter_map(|n| all.iter().find(|c| c.name.eq_ignore_ascii_case(n))).collect();
    let length = list.iter().map(|c| c.length).fold(0.0, f32::max);
    nyxara_core::error::ensure!(!list.is_empty() && length > 0.0, "this file has no such clip");
    let total = ((length * RATE).round() as usize + 1).min(120_000);
    let mut known: HashMap<u32, Option<Animation>> = HashMap::new();
    let mut turns: HashMap<u32, Vec<Option<[f32; 4]>>> = HashMap::new();
    let mut places: HashMap<u32, Vec<Option<[f32; 3]>>> = HashMap::new();
    let mut lost = 0u32;
    for c in list {
        let mut from = 0.0f32;
        for (long, windows) in &c.pieces {
            let (a, b) = ((from * RATE).round() as usize, (((from + long) * RATE).round() as usize).min(total - 1));
            let mut moved = HashSet::new();
            for w in windows {
                let anim = known.entry(w.number).or_insert_with(|| w.here.and_then(|at| clip::animation(d, at + 0x10).ok().flatten()).or_else(|| beside.find(w.number)));
                let Some(anim) = anim.as_ref().filter(|x| x.frames > 0) else {
                    lost += 1;
                    continue;
                };
                let fps = if anim.duration > 0.0 && anim.frames > 1 { (anim.frames - 1) as f32 / anim.duration } else { 0.0 };
                let camera = anim.tracks.iter().any(|track| track.kind == VIEW);
                for (i, track) in anim.tracks.iter().enumerate() {
                    let Some((bone, turn)) = target(track, camera) else { continue };
                    // what plays together may move the same bone: the first of them does
                    if !moved.insert((bone, turn)) {
                        continue;
                    }
                    for f in a..=b {
                        let x = ((w.start + (f as f32 / RATE - from).max(0.0) * w.rate) * fps).clamp(0.0, (anim.frames - 1) as f32);
                        let (lo, k) = (x as usize, x.fract());
                        let hi = (lo + 1).min(anim.frames - 1);
                        let (p, q) = (&anim.values[lo][4 * i..4 * i + 4], &anim.values[hi][4 * i..4 * i + 4]);
                        if turn {
                            if p.iter().chain(q).any(|v| !v.is_finite()) {
                                continue;
                            }
                            let side = if p.iter().zip(q).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
                            let v: [f32; 4] = std::array::from_fn(|c| p[c] + (q[c] * side - p[c]) * k);
                            let l = v.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
                            turns.entry(bone).or_insert_with(|| vec![None; total])[f] = Some([v[0] / l, v[2] / l, -v[1] / l, v[3] / l]);
                        } else {
                            let numbers = if bone == VIEW_BONE { 1 } else { 3 };
                            if p[..numbers].iter().chain(&q[..numbers]).any(|v| !v.is_finite()) {
                                continue;
                            }
                            let v: [f32; 3] = std::array::from_fn(|c| if c < numbers { p[c] + (q[c] - p[c]) * k } else { 0.0 });
                            places.entry(bone).or_insert_with(|| vec![None; total])[f] = Some([v[0], v[2], -v[1]]);
                        }
                    }
                }
            }
            from += long;
        }
    }
    let mut bones: Vec<u32> = turns.keys().chain(places.keys()).copied().collect();
    bones.sort_unstable();
    bones.dedup();
    let mut out = b"NXA1".to_vec();
    out.extend((total as u32).to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((bones.len() as u32).to_le_bytes());
    out.extend(lost.to_le_bytes());
    for b in bones {
        let (t, p) = (turns.get(&b), places.get(&b));
        out.extend(b.to_le_bytes());
        out.extend((t.is_some() as u32 | (p.is_some() as u32) << 1).to_le_bytes());
        if let Some(t) = t {
            held(t).context("no turns")?.iter().flatten().for_each(|v| out.extend(((v * 32767.0) as i16).to_le_bytes()));
        }
        if let Some(p) = p {
            held(p).context("no places")?.iter().flatten().for_each(|v| out.extend(v.to_le_bytes()));
        }
    }
    Ok(out)
}

/// A movement that `motion` made, for a glTF file: `name` is what it is called there.
pub fn as_move(name: &str, motion: &[u8]) -> Result<Move> {
    let mut from = Cursor { bytes: motion, at: 0 };
    nyxara_core::error::ensure!(from.take(4)? == b"NXA1", "this is no movement");
    let count = from.get::<u32>()? as usize;
    let (rate, all) = (from.get::<f32>()?, from.get::<u32>()?);
    from.get::<u32>()?;
    let mut bones = Vec::new();
    for _ in 0..all {
        let [bone, has] = from.get::<[u32; 2]>()?;
        let turns = if has & 1 != 0 { Some(from.list::<[i16; 4]>(count)?.into_iter().map(|turn| {
            // glTF wants them to have the length 1, which they do not quite have with 16 bits
            let turn = turn.map(|part| f32::from(part) / 32767.0);
            let length = turn.iter().map(|part| part * part).sum::<f32>().sqrt().max(1e-6);
            turn.map(|part| part / length)
        }).collect()) } else { None };
        let places = if has & 2 != 0 { Some(from.list::<[f32; 3]>(count)?) } else { None };
        // the view of a camera is no place
        if bone != VIEW_BONE { bones.push(BoneMove { bone, turns, places }); }
    }
    Ok(Move { name: name.into(), rate, bones, forms: Vec::new() })
}

/// Pictures that nothing says anything about keep what was before them.
fn held<const N: usize>(v: &[Option<[f32; N]>]) -> Option<Vec<[f32; N]>> {
    let mut last = v.iter().flatten().next().copied()?;
    Some(v.iter().map(|x| {
        last = x.unwrap_or(last);
        last
    }).collect())
}

#[cfg(test)]
mod tests {
    use nyxara_formats::animation::scene::*;

    #[test]
    fn a_dictionary_names_its_clips_and_their_pieces() {
        let mut d = vec![0u8; 0x400];
        let mut put = |o: usize, b: &[u8]| d[o..o + b.len()].copy_from_slice(b);
        let p = |o: usize| (BASE + o as u64).to_le_bytes();
        put(0x48, &p(0x100));
        put(0x50, &1u32.to_le_bytes());
        put(0x100, &p(0x110)); // one bucket, one entry
        put(0x118, &p(0x140));
        put(0x140 + 0x28, &p(0x200));
        put(0x200, b"pack:/lucia.clip\0");
        put(0x140 + 0x68, &p(0x240));
        put(0x140 + 0x70, &2u16.to_le_bytes());
        for (i, long) in [1.5f32, 0.5].iter().enumerate() {
            put(0x240 + 24 * i, &p(0x280 + 0x38 * i));
            put(0x240 + 24 * i + 8, &1u16.to_le_bytes());
            put(0x240 + 24 * i + 0x10, &long.to_le_bytes());
            put(0x280 + 0x38 * i + 8, &(7 + i as u32).to_le_bytes());
            put(0x280 + 0x38 * i + 0x30, &1f32.to_le_bytes());
        }
        let c = clips(&d);
        assert_eq!((c.len(), c[0].name.as_str(), c[0].length, c[0].pieces.len()), (1, "lucia", 2.0, 2));
        assert_eq!((c[0].pieces[1].1[0].number, c[0].pieces[1].1[0].here), (8, None));
        let m = motion(&d, &["lucia"], &Beside::new(Vec::new())).unwrap();
        assert_eq!((&m[..4], u32_at(&m, 4), u32_at(&m, 12), u32_at(&m, 16)), (&b"NXA1"[..], Some(61), Some(0), Some(2)), "nothing found, and it says so");
        assert!(as_move("lucia", &m).unwrap().bones.is_empty() && as_move("x", &m[..12]).is_err());

        // a bone that turns, and the view of a camera
        let mut m = b"NXA1".to_vec();
        for number in [2, 30f32.to_bits(), 2, 0, 77, 1] { m.extend(number.to_le_bytes()); }
        for part in [0i16, 0, 0, 32767, 0, 16384, 0, 16384] { m.extend(part.to_le_bytes()); }
        for number in [VIEW_BONE, 2, 50f32.to_bits(), 0, 0, 50f32.to_bits(), 0, 0] { m.extend(number.to_le_bytes()); }
        let made = as_move("turn", &m).unwrap();
        let turns = made.bones[0].turns.as_ref().unwrap();
        assert_eq!((made.bones.len(), made.bones[0].bone, turns[0]), (1, 77, [0.0, 0.0, 0.0, 1.0]));
        assert!((turns[1][1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
        assert_eq!(held(&[None, Some([1.0]), None]), Some(vec![[1.0]; 3]));
    }

    fn track(bone: u32, kind: u32, form: u32) -> clip::Track {
        clip::Track { bone, kind, form }
    }

    #[test]
    fn a_clip_says_by_its_bones_what_it_moves() {
        let bones = |list: &[&str]| list.iter().map(|b| nyxara_core::hash::joaat(b)).collect::<HashSet<u32>>();
        let (person, deer) = (["SKEL_ROOT", "SKEL_Pelvis", "SKEL_Head", "SKEL_L_Hand"], ["SKEL_ROOT", "SKEL_Pelvis", "SKEL_Head", "SKEL_Tail0", "SKEL_L_Hoof"]);
        let bodies = Bodies { people: bones(&person), animals: vec![("crm_deer_agh_f_00".into(), bones(&deer)), ("crb_seagull_00".into(), bones(&["SKEL_ROOT", "SKEL_L_Wing"]))] };
        let turned = |list: &[&str]| list.iter().map(|b| track(nyxara_core::hash::joaat(b), clip::ROTATION, 0)).collect::<Vec<_>>();
        assert_eq!(bodies.moves(&turned(&person), false).0.name(), "person");
        assert_eq!(bodies.moves(&turned(&deer), true).0.name(), "animal");
        assert_eq!(bodies.moves(&turned(&["door_l"]), false).0.name(), "thing");
        assert_eq!(bodies.moves(&[track(0, VIEW, 4), track(0, CAMERA_PLACE, 2)], false).0.name(), "camera");
        assert_eq!(bodies.moves(&[track(nyxara_core::hash::joaat("FACIAL_jaw"), EXPRESSION, 2)], false).0.name(), "face");
        assert_eq!(bodies.moves(&[], false).0.name(), "");
        assert_eq!(bodies.animals(&bones(&deer), "creatures@mammal@deer@idle"), ["crm_deer_agh_f_00"]);
    }

    #[test]
    fn a_body_is_carried_by_its_mover_and_a_camera_by_its_own_tracks() {
        assert_eq!(target(&track(0, MOVER_TURN, 0), false).map(|t| t.0), Some(PLACE_BONE));
        assert_eq!(target(&track(0, CAMERA_PLACE, 2), true).map(|t| t.0), Some(PLACE_BONE));
        assert_eq!(target(&track(0, VIEW, 4), true).map(|t| t.0), Some(VIEW_BONE));
        assert_eq!(target(&track(7, EXPRESSION, 2), false), None);
        // the root of the skeleton has the height and the lean of the body
        let root = nyxara_core::hash::joaat("SKEL_ROOT");
        assert_eq!(target(&track(root, clip::ROTATION, 0), false).map(|t| t.0), Some(root));
    }
}
