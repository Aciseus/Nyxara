//! What plays: the clips of a clip dictionary (`.zcd`), and from them the movement of a body.
//!
//! A dictionary has its name at +0x38 and its clips in a hash table (+0x48, buckets u32 at +0x50; entries of a key, the
//! clip at +8 and the next entry at +0x10). A clip has its sort at +0x20 and its name at +0x28. One of the sort 2 has
//! pieces, one after the other in time, at +0x68 (count u16 +0x70; the whole length f32 +0x78). A piece is 24 bytes: its
//! windows, their count (u16 +8) and its length (f32 +0x10). Windows of one piece play together, each 0x38 bytes: the
//! animation (null when it lies in another file), its number (u32 +8), where in the animation it starts and ends (f32
//! +0x28 and +0x2C) and how fast it goes (f32 +0x30). The other files are `<dictionary>-<n>.zad`, tables of animations made
//! the same way. A clip of the sort 1, as things of the map have, is a single animation: +0x68 is its address, and where it
//! starts, where it ends and how fast it goes are at +0x90, +0x94 and +0x98.

use nyxara_core::error::{Context, Result};
use nyxara_core::resource::Cursor;
use nyxara_formats::animation::animation::{self, Animation};
use nyxara_formats::model::{BoneMove, Move};
use std::collections::{BTreeMap, HashMap, HashSet};

const BASE: u64 = 0x5000_0000;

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
/// A text has 16 bytes: its address and its length, or up to 15 letters themselves. Then the last byte has its highest bit,
/// and below that how many there are.
fn text(d: &[u8], o: usize) -> Option<String> {
    let own = d.get(o..o + 16)?;
    let letters = if own[15] & 0x80 != 0 {
        own.get(..(own[15] & 0x7F) as usize)?
    } else {
        let s = d.get(ptr(d, o)?..)?;
        &s[..s.iter().take(400).position(|b| *b == 0)?]
    };
    Some(String::from_utf8_lossy(letters).into_owned())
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

/// A clip that is a single animation.
const SINGLE: u32 = 1;

pub fn clips(d: &[u8]) -> Vec<Clip> {
    let mut out: Vec<(String, Clip)> = table(d).into_iter().filter_map(|(_, c)| {
        let (name, list) = (text(d, c + 0x28)?, ptr(d, c + 0x68)?);
        let pieces: Vec<_> = if u32_at(d, c + 0x20)? == SINGLE {
            let [start, end, rate] = [0x90, 0x94, 0x98].map(|at| f32_at(d, c + at));
            let (start, rate) = (start?, rate.filter(|rate| *rate > 0.0)?);
            vec![(((end? - start) / rate).clamp(0.0, 3600.0), vec![Window { here: Some(list), number: 0, start, rate }])]
        } else {
            (0..u16_at(d, c + 0x70)?).filter_map(|i| {
                let g = list + 24 * i;
                let (at, k) = (ptr(d, g)?, u16_at(d, g + 8)?);
                let windows = (0..k).filter_map(|j| {
                    let w = at + 0x38 * j;
                    Some(Window { here: ptr(d, w), number: u32_at(d, w + 8)?, start: f32_at(d, w + 0x28)?, rate: f32_at(d, w + 0x30)? })
                }).collect();
                Some((f32_at(d, g + 0x10)?.clamp(0.0, 3600.0), windows))
            }).collect()
        };
        let (place, name) = name.rsplit_once('/').unwrap_or(("", &name));
        let place = place.rsplit('/').next().unwrap_or(place).to_string();
        Some((place, Clip { name: name.trim_end_matches(".clip").to_string(), length: pieces.iter().map(|p| p.0).sum(), pieces }))
    }).collect();
    out.sort_by_cached_key(|(place, clip)| (clip.name.to_lowercase(), place.clone()));
    // the big dictionaries have clips of many smaller ones, and some of these have the same name
    for same in out.chunk_by_mut(|a, b| a.1.name.eq_ignore_ascii_case(&b.1.name)).filter(|same| same.len() > 1) {
        let words: Vec<Vec<String>> = same.iter().map(|one| one.0.split('@').map(str::to_string).collect()).collect();
        let shared = (0..words[0].len()).take_while(|&i| words.iter().all(|other| other.get(i) == words[0].get(i))).count();
        for ((_, clip), own) in same.iter_mut().zip(&words).filter(|(_, own)| own.len() > shared) {
            clip.name = format!("{}/{}", own[shared..].join("@"), clip.name);
        }
    }
    out.into_iter().map(|one| one.1).collect()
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
    fn tracks(&self, n: u32) -> Option<Vec<animation::Track>> {
        let (d, at) = self.0.iter().find_map(|(d, t)| Some((d, *t.get(&n)?)))?;
        animation::tracks(d, at + 0x10)
    }
    fn find(&self, n: u32) -> Option<Animation> {
        let (d, at) = self.0.iter().find_map(|(d, t)| Some((d, *t.get(&n)?)))?;
        animation::animation(d, at + 0x10).ok().flatten()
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
    /// Only the pictures on a thing, such as those of a neon sign or of running water.
    Surface,
    /// Only the steering and the pedals of a recorded drive. The way of the vehicle is a clip of its own.
    Input,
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
            Moves::Surface => "surface",
            Moves::Input => "input",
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
    pub fn moves(&self, tracks: &[animation::Track], creature: bool) -> (Moves, HashSet<u32>) {
        let has = |kinds: &[u32]| tracks.iter().any(|track| kinds.contains(&track.kind));
        if has(&[VIEW]) {
            return (Moves::Camera, HashSet::new());
        }
        let bones: HashSet<u32> = tracks.iter().filter_map(|track| target(track, false)).map(|to| to.0).filter(|bone| *bone > VIEW_BONE).collect();
        let kind = if bones.is_empty() {
            let kinds: [(&[u32], Moves); 4] = [(&[EXPRESSION], Moves::Face), (&[MOVER_PLACE, MOVER_TURN], Moves::Thing), (&SLIDES, Moves::Surface), (&[INPUT], Moves::Input)];
            kinds.into_iter().find(|(kinds, _)| has(kinds)).map_or(Moves::Nothing, |(_, moves)| moves)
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
pub fn tracks(d: &[u8], c: &Clip, beside: &Beside) -> (Vec<animation::Track>, u32) {
    let (mut all, mut lost, mut seen): (Vec<animation::Track>, u32, Vec<(Option<usize>, u32)>) = Default::default();
    for w in c.pieces.iter().flat_map(|p| &p.1) {
        if seen.contains(&(w.here, w.number)) {
            continue;
        }
        seen.push((w.here, w.number));
        match w.here.and_then(|at| animation::tracks(d, at + 0x10)).or_else(|| beside.tracks(w.number)) {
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
/// `shaderslideu` and `shaderslidev`: how far the pictures of a surface have gone to the side and down. The "bone" is the number of the
/// shader in the model.
const SLIDES: [u32; 2] = [0x165B_91C5, 0x20C8_269A];
/// `vehicleinput`: the steering and the pedals.
const INPUT: u32 = 0xBD65_38DD;
/// The bones that have what is no bone's: where the body is (or the camera), and the first number of a camera's view.
const PLACE_BONE: u32 = 0;
const VIEW_BONE: u32 = 1;

/// Which bone a track goes to, and whether it turns it. None for what the pictures do not show.
fn target(track: &animation::Track, camera: bool) -> Option<(u32, bool)> {
    use nyxara_core::hash::joaat;
    match (track.kind, track.form, track.bone) {
        (MOVER_TURN, 0, 0) if !camera => Some((PLACE_BONE, true)),
        (MOVER_PLACE, 2, 0) if !camera => Some((PLACE_BONE, false)),
        (CAMERA_TURN, 0, 0) if camera => Some((PLACE_BONE, true)),
        (CAMERA_PLACE, 2, 0) if camera => Some((PLACE_BONE, false)),
        (VIEW, 4, 0) => Some((VIEW_BONE, false)),
        (animation::ROTATION | animation::TRANSLATION, _, 0) => None,
        (animation::ROTATION | animation::TRANSLATION, _, bone) if bone == joaat("oh_mover") => None,
        (animation::ROTATION, 0, bone) => Some((bone, true)),
        (animation::TRANSLATION, 2, bone) => Some((bone, false)),
        _ => None,
    }
}

/// The most pictures that one movement has, so that a clip of an hour does not fill the memory.
const MOST: f32 = 120_000.0;

/// What a bone has in a movement.
const TURNS: u32 = 1;
const MOVES: u32 = 2;
/// It is turned the same way in all pictures, or at the same place: there is only one.
const TURNED: u32 = 4;
const PLACED: u32 = 8;

/// One piece of a clip in a movement.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    from: f32,
    long: f32,
    /// Pictures a second. The last picture is at the end of the piece, whenever that is.
    rate: f32,
}

impl Piece {
    fn pictures(&self) -> usize {
        (self.long * self.rate - 0.001).ceil().max(0.0) as usize + 1
    }

    /// When a picture is, from the start of the piece.
    fn time(&self, picture: usize) -> f32 {
        (picture as f32 / self.rate).min(self.long)
    }
}

/// `NXA2`, u32 pieces, u32 bones, u32 animations that were not found; for each piece where it starts and how long it is (f32,
/// in seconds), how many pictures a second it has (f32) and how many there are (u32); then for each bone its number (u32) and
/// what it has (u32, see `TURNS`), for every picture its turn (four i16, those of bone 0 four f32) and for every picture its
/// place (three f32). A clip has a piece for each camera, and between the last picture of one and the first of the next there
/// is nothing: everybody is somewhere else at once. The pictures are the game's own, as many as it has. The game's axes are
/// turned to glTF's, as `convert` turns the bones. Bone 0 is where the whole body or camera is, and the first number of bone
/// 1's place how many degrees a camera sees.
///
/// At the end are the surfaces whose pictures move: how many (u32), and for each the number of its shader (u32) and for every
/// picture how far they have gone to the side and down (two f32, 1 is a whole picture).
pub fn motion(d: &[u8], name: &str, beside: &Beside) -> Result<Vec<u8>> {
    let clip = clips(d).into_iter().find(|clip| clip.name.eq_ignore_ascii_case(name)).filter(|clip| clip.length > 0.0).context("this file has no such clip")?;
    let mut known: HashMap<(Option<usize>, u32), Option<Animation>> = HashMap::new();
    let mut lost = 0u32;
    for w in clip.pieces.iter().flat_map(|piece| &piece.1) {
        let found = known.entry((w.here, w.number)).or_insert_with(|| {
            w.here.and_then(|at| animation::animation(d, at + 0x10).ok().flatten()).or_else(|| beside.find(w.number)).filter(|found| found.frames > 0)
        });
        lost += found.is_none() as u32;
    }
    let speed = |anim: &Animation| if anim.duration > 0.0 && anim.frames > 1 { (anim.frames - 1) as f32 / anim.duration } else { 0.0 };

    let mut from = 0.0;
    let mut pieces: Vec<Piece> = clip.pieces.iter().map(|(long, windows)| {
        let rate = windows.iter().filter_map(|w| Some(speed(known[&(w.here, w.number)].as_ref()?) * w.rate)).fold(1.0, f32::max).min(120.0);
        let piece = Piece { from, long: *long, rate: if (rate - rate.round()).abs() < 0.01 { rate.round() } else { rate } };
        from += long;
        piece
    }).collect();
    let many = pieces.iter().map(|piece| piece.pictures() as f32).sum::<f32>();
    if many > MOST { pieces.iter_mut().for_each(|piece| piece.rate *= MOST / many); }
    let total = pieces.iter().map(Piece::pictures).sum::<usize>();

    let mut turns: HashMap<u32, Vec<Option<[f32; 4]>>> = HashMap::new();
    let mut places: HashMap<u32, Vec<Option<[f32; 3]>>> = HashMap::new();
    let mut slides: BTreeMap<u32, Vec<[f32; 2]>> = BTreeMap::new();
    let mut first = 0;
    for (piece, (_, windows)) in pieces.iter().zip(&clip.pieces) {
        let (mut moved, mut slid) = (HashSet::new(), HashSet::new());
        for w in windows {
            let Some(anim) = &known[&(w.here, w.number)] else { continue };
            let (speed, camera) = (speed(anim), anim.tracks.iter().any(|track| track.kind == VIEW));
            let place = |piece: &Piece, picture: usize| ((w.start + piece.time(picture) * w.rate) * speed).clamp(0.0, (anim.frames - 1) as f32);
            for (i, track) in anim.tracks.iter().enumerate() {
                if let Some(side) = SLIDES.iter().position(|kind| *kind == track.kind && track.form == 4) {
                    if !slid.insert((track.bone, side)) { continue; }
                    let all = slides.entry(track.bone).or_insert_with(|| vec![[0.0; 2]; total]);
                    for picture in 0..piece.pictures() {
                        // a sign jumps from one of its pictures to the next, and there is nothing in between
                        let far = anim.values[place(piece, picture).round() as usize][4 * i];
                        if far.is_finite() { all[first + picture][side] = far; }
                    }
                    continue;
                }
                let Some((bone, turn)) = target(track, camera) else { continue };
                // what plays together may move the same bone: the first of them does
                if !moved.insert((bone, turn)) {
                    continue;
                }
                for picture in 0..piece.pictures() {
                    let x = place(piece, picture);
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
                        turns.entry(bone).or_insert_with(|| vec![None; total])[first + picture] = Some([v[0] / l, v[2] / l, -v[1] / l, v[3] / l]);
                    } else {
                        let numbers = if bone == VIEW_BONE { 1 } else { 3 };
                        if p[..numbers].iter().chain(&q[..numbers]).any(|v| !v.is_finite()) {
                            continue;
                        }
                        let v: [f32; 3] = std::array::from_fn(|c| if c < numbers { p[c] + (q[c] - p[c]) * k } else { 0.0 });
                        places.entry(bone).or_insert_with(|| vec![None; total])[first + picture] = Some([v[0], v[2], -v[1]]);
                    }
                }
            }
        }
        let recorded = windows.iter().filter_map(|w| Some(speed(known[&(w.here, w.number)].as_ref()?))).fold(piece.rate, f32::min);
        steady(&mut turns, &mut places, first..first + piece.pictures(), recorded);
        first += piece.pictures();
    }

    let mut bones: Vec<u32> = turns.keys().chain(places.keys()).copied().collect();
    bones.sort_unstable();
    bones.dedup();
    let mut out = b"NXA2".to_vec();
    for number in [pieces.len() as u32, bones.len() as u32, lost] { out.extend(number.to_le_bytes()); }
    for piece in &pieces {
        for number in [piece.from, piece.long, piece.rate] { out.extend(number.to_le_bytes()); }
        out.extend((piece.pictures() as u32).to_le_bytes());
    }
    for bone in bones {
        let (turns, places) = (turns.get(&bone).and_then(|all| held(all)), places.get(&bone).and_then(|all| held(all)));
        let has = |some: bool, one: bool, all: u32, same: u32| if some { all | if one { same } else { 0 } } else { 0 };
        let one = [turns.as_ref().is_some_and(|all| all.len() == 1), places.as_ref().is_some_and(|all| all.len() == 1)];
        out.extend(bone.to_le_bytes());
        out.extend((has(turns.is_some(), one[0], TURNS, TURNED) | has(places.is_some(), one[1], MOVES, PLACED)).to_le_bytes());
        for part in turns.iter().flatten().flatten() {
            // where the whole body or a camera looks is seen far away
            if bone == PLACE_BONE { out.extend(part.to_le_bytes()) } else { out.extend(((part * 32767.0).round() as i16).to_le_bytes()) }
        }
        places.iter().flatten().flatten().for_each(|part| out.extend(part.to_le_bytes()));
    }
    out.extend((slides.len() as u32).to_le_bytes());
    for (shader, all) in slides {
        out.extend(shader.to_le_bytes());
        all.iter().flatten().for_each(|part| out.extend(part.to_le_bytes()));
    }
    Ok(out)
}

/// A movement that `motion` made, for a glTF file: `name` is what it is called there.
pub fn as_move(name: &str, motion: &[u8]) -> Result<Move> {
    let mut from = Cursor { bytes: motion, at: 0 };
    nyxara_core::error::ensure!(from.take(4)? == b"NXA2", "this is no movement");
    let [pieces, all, _] = from.get::<[u32; 3]>()?;
    let mut times: Vec<f32> = Vec::new();
    for _ in 0..pieces {
        let ([start, long, rate], count) = (from.get::<[f32; 3]>()?, from.get::<u32>()? as usize);
        let piece = Piece { from: start, long, rate };
        nyxara_core::error::ensure!(rate > 0.0 && count == piece.pictures(), "this is no movement");
        for picture in 0..count {
            // two pictures cannot have the same time in a glTF file, so a cut takes a moment there
            let time = start + piece.time(picture);
            times.push(times.last().map_or(time, |last| time.max(last + 0.0005)));
        }
    }
    let mut bones = Vec::new();
    for _ in 0..all {
        let [bone, has] = from.get::<[u32; 2]>()?;
        let count = |same: u32| if has & same != 0 { 1 } else { times.len() };
        let turns = if has & TURNS == 0 {
            None
        } else if bone == PLACE_BONE {
            Some(from.list::<[f32; 4]>(count(TURNED))?)
        } else {
            Some(from.list::<[i16; 4]>(count(TURNED))?.into_iter().map(|turn| {
                // glTF wants them to have the length 1, which they do not quite have with 16 bits
                let turn = turn.map(|part| f32::from(part) / 32767.0);
                let length = turn.iter().map(|part| part * part).sum::<f32>().sqrt().max(1e-6);
                turn.map(|part| part / length)
            }).collect())
        };
        let places = if has & MOVES != 0 { Some(from.list::<[f32; 3]>(count(PLACED))?) } else { None };
        // the view of a camera is no place
        if bone != VIEW_BONE { bones.push(BoneMove { bone, turns, places }); }
    }
    Ok(Move { name: name.into(), times, bones, forms: Vec::new() })
}

/// So many bones have to leap at once before it counts as a wrong picture. One bone alone may well be that quick.
const LEAPS: usize = 8;
/// Only in recordings with at least so many pictures a second is a leap there and back a mistake. In others it is a wingbeat, or a step
/// of a dance that is stored with two pictures a second.
const QUICK: f32 = 50.0;

/// Some recordings of the game have a picture, seldom two or three, in which the whole body is as at another moment or turned
/// round: it leaps there and right back. Such pictures become the way between those beside them.
fn steady(turns: &mut HashMap<u32, Vec<Option<[f32; 4]>>>, places: &mut HashMap<u32, Vec<Option<[f32; 3]>>>, pictures: std::ops::Range<usize>, rate: f32) {
    if rate < QUICK { return; }
    let like = |a: &[f32; 4], b: &[f32; 4]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    for at in pictures.start + 1..pictures.end {
        // the more pictures, the farther it has to be: 20 degrees for one, and 74 for more
        let leaps = |wrong: usize, all: &[Option<[f32; 4]>]| {
            let (Some(last), Some(next), far) = (all[at - 1], all[at + wrong], if wrong == 1 { 0.985 } else { 0.8 }) else { return false };
            like(&last, &next).abs() > 0.996 && all[at..at + wrong].iter().flatten().any(|this| like(&last, this).abs() < far)
        };
        let Some(wrong) = (1..=3).take_while(|wrong| at + wrong < pictures.end).find(|wrong| turns.values().filter(|all| leaps(*wrong, all)).count() >= LEAPS) else { continue };
        for (number, k) in (0..wrong).map(|number| (at + number, (number + 1) as f32 / (wrong + 1) as f32)) {
            for all in turns.values_mut() {
                let (Some(last), Some(next)) = (all[at - 1], all[at + wrong]) else { continue };
                let side = if like(&last, &next) < 0.0 { -1.0 } else { 1.0 };
                let between: [f32; 4] = std::array::from_fn(|part| last[part] + (next[part] * side - last[part]) * k);
                let long = like(&between, &between).sqrt().max(1e-6);
                all[number] = Some(between.map(|part| part / long));
            }
            for all in places.values_mut() {
                let (Some(last), Some(next)) = (all[at - 1], all[at + wrong]) else { continue };
                all[number] = Some(std::array::from_fn(|part| last[part] + (next[part] - last[part]) * k));
            }
        }
    }
}

/// Pictures that nothing says anything about keep what was before them. If all are the same, one is enough.
fn held<const N: usize>(all: &[Option<[f32; N]>]) -> Option<Vec<[f32; N]>> {
    let mut last = all.iter().flatten().next().copied()?;
    if all.iter().flatten().all(|one| *one == last) { return Some(vec![last]); }
    Some(all.iter().map(|one| {
        last = one.unwrap_or(last);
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
        let m = motion(&d, "lucia", &Beside::new(Vec::new())).unwrap();
        assert_eq!((&m[..4], u32_at(&m, 4), u32_at(&m, 8), u32_at(&m, 12)), (&b"NXA2"[..], Some(2), Some(0), Some(2)), "nothing found, and it says so");
        assert_eq!((f32_at(&m, 32), f32_at(&m, 36)), (Some(1.5), Some(0.5)), "the second piece starts where the first ends");
        assert_eq!((m.len(), u32_at(&m, 48)), (52, Some(0)), "no surface has a picture that moves");
        assert!(as_move("lucia", &m).unwrap().bones.is_empty() && as_move("x", &m[..12]).is_err());
    }

    #[test]
    fn a_piece_has_its_last_picture_at_its_end() {
        let piece = Piece { from: 2.0, long: 0.11, rate: 30.0 };
        assert_eq!((piece.pictures(), piece.time(3), piece.time(4)), (5, 0.1, 0.11));
        // 2.4 seconds are 144 pictures and the first one, whatever is left of the numbers
        assert_eq!((Piece { from: 0.0, long: 2.4, rate: 60.0 }.pictures(), Piece { from: 0.0, long: 0.0, rate: 60.0 }.pictures()), (145, 1));
    }

    #[test]
    fn a_single_wrong_picture_is_bridged() {
        let (still, far) = (Some([0.0, 0.0, 0.0, 1.0]), Some([1.0, 0.0, 0.0, 0.0]));
        let body = |wrong: u32| -> HashMap<u32, Vec<Option<[f32; 4]>>> { (0..10).map(|bone| (bone, vec![still, still, if bone < wrong { far } else { still }, still, far])).collect() };
        let mut places = HashMap::from([(0, [0.0, 1.0, 9.0, 3.0, 4.0].map(|x| Some([x, 0.0, 0.0])).to_vec())]);
        let mut turns = body(8);
        steady(&mut turns, &mut places, 0..5, 60.0);
        // the last picture is far away, too, but nobody comes back from there
        assert!(turns.values().all(|all| *all == [still, still, still, still, far]));
        assert_eq!(places[&0][2], Some([2.0, 0.0, 0.0]));
        // a few quick bones are no mistake, and neither is what the next piece begins with
        let mut quick = body(7);
        steady(&mut quick, &mut places, 0..5, 60.0);
        assert_eq!(quick, body(7));
        let mut cut = body(10);
        steady(&mut cut, &mut places, 0..3, 60.0);
        assert_eq!(cut, body(10));
        // up to three pictures, if it turns nearly round in them
        let long = |there: [f32; 4]| -> HashMap<u32, Vec<Option<[f32; 4]>>> { (0..10).map(|bone| (bone, vec![still, Some(there), Some(there), Some(there), still])).collect() };
        let mut round = long([1.0, 0.0, 0.0, 0.0]);
        steady(&mut round, &mut HashMap::new(), 0..5, 60.0);
        assert!(round.values().flatten().all(|one| *one == still));
        let mut nod = long([0.6, 0.0, 0.0, 0.8001]);
        steady(&mut nod, &mut HashMap::new(), 0..5, 60.0);
        assert_eq!(nod, long([0.6, 0.0, 0.0, 0.8001]));
        // with fewer pictures a second a whole body can be that quick, such as a bird that beats its wings
        steady(&mut cut, &mut places, 0..5, 30.0);
        assert_eq!(cut, body(10));
    }

    #[test]
    fn a_movement_for_other_programs_has_the_game_s_times() {
        // two pieces of two pictures: a bone that turns, one that stays as it is, and the view of a camera
        let mut m = b"NXA2".to_vec();
        for number in [2u32, 3, 0] { m.extend(number.to_le_bytes()); }
        for from in [0f32, 0.5] {
            for number in [from, 0.5, 2.0] { m.extend(number.to_le_bytes()); }
            m.extend(2u32.to_le_bytes());
        }
        for number in [77u32, TURNS] { m.extend(number.to_le_bytes()); }
        for part in [0i16, 0, 0, 32767, 0, 16384, 0, 16384].repeat(2) { m.extend(part.to_le_bytes()); }
        for number in [78, MOVES | PLACED, 1f32.to_bits(), 0, 0] { m.extend(number.to_le_bytes()); }
        for number in [VIEW_BONE, MOVES | PLACED, 50f32.to_bits(), 0, 0] { m.extend(number.to_le_bytes()); }
        let made = as_move("turn", &m).unwrap();
        assert_eq!(made.times, [0.0, 0.5, 0.5005, 1.0]);
        let turns = made.bones[0].turns.as_ref().unwrap();
        assert_eq!((made.bones.len(), made.bones[0].bone, turns.len(), turns[0]), (2, 77, 4, [0.0, 0.0, 0.0, 1.0]));
        assert!((turns[1][1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
        assert_eq!(made.bones[1].places, Some(vec![[1.0, 0.0, 0.0]]));
        assert_eq!((held(&[None, Some([1.0]), None]), held(&[Some([1.0]), Some([2.0]), None])), (Some(vec![[1.0]]), Some(vec![[1.0], [2.0], [2.0]])));
    }

    #[test]
    fn short_names_single_animations_and_names_that_are_there_twice() {
        let mut d = vec![0u8; 0x1000];
        let mut put = |o: usize, b: &[u8]| d[o..o + b.len()].copy_from_slice(b);
        let p = |o: usize| (BASE + o as u64).to_le_bytes();
        put(0x48, &p(0x100));
        put(0x50, &1u32.to_le_bytes());
        put(0x100, &p(0x200));
        let names = ["pack:/-90.clip", "pack:/wheel_01.clip", "pack:/a@b@c/turn.clip", "pack:/a@b@d@e/turn.clip", "pack:/a@b/turn.clip"];
        for (i, name) in names.iter().enumerate() {
            let (entry, clip) = (0x200 + 0x20 * i, 0x400 + 0x100 * i);
            put(entry + 8, &p(clip));
            if i + 1 < names.len() { put(entry + 0x10, &p(entry + 0x20)); }
            // the first name is so short that it is in the clip itself
            if i == 0 {
                put(clip + 0x28, name.as_bytes());
                put(clip + 0x37, &[0x80 | name.len() as u8]);
            } else {
                put(clip + 0x28, &p(0x300 + 0x20 * i));
                put(0x300 + 0x20 * i, name.as_bytes());
            }
            put(clip + 0x68, &p(0xB00 + 0x20 * i));
            if i == 1 {
                put(clip + 0x20, &SINGLE.to_le_bytes());
                for (at, number) in [(0x90, 1f32), (0x94, 4.0), (0x98, 2.0)] { put(clip + at, &number.to_le_bytes()); }
            } else {
                put(clip + 0x20, &2u32.to_le_bytes());
                put(clip + 0x70, &1u16.to_le_bytes());
                put(0xB00 + 0x20 * i, &p(0xC00));
                put(0xB00 + 0x20 * i + 8, &1u16.to_le_bytes());
                put(0xB00 + 0x20 * i + 0x10, &0.5f32.to_le_bytes());
            }
        }
        let all = clips(&d);
        assert_eq!(all.iter().map(|clip| (&clip.name[..], clip.length)).collect::<Vec<_>>(), [("-90", 0.5), ("turn", 0.5), ("c/turn", 0.5), ("d@e/turn", 0.5), ("wheel_01", 1.5)]);
        let window = &all[4].pieces[0].1[0];
        assert_eq!((window.here, window.start, window.rate), (Some(0xB20), 1.0, 2.0));
        assert!(motion(&d, "d@e/turn", &Beside::new(Vec::new())).is_ok() && motion(&d, "e/turn", &Beside::new(Vec::new())).is_err());
    }

    fn track(bone: u32, kind: u32, form: u32) -> animation::Track {
        animation::Track { bone, kind, form }
    }

    #[test]
    fn a_clip_says_by_its_bones_what_it_moves() {
        let bones = |list: &[&str]| list.iter().map(|b| nyxara_core::hash::joaat(b)).collect::<HashSet<u32>>();
        let (person, deer) = (["SKEL_ROOT", "SKEL_Pelvis", "SKEL_Head", "SKEL_L_Hand"], ["SKEL_ROOT", "SKEL_Pelvis", "SKEL_Head", "SKEL_Tail0", "SKEL_L_Hoof"]);
        let bodies = Bodies { people: bones(&person), animals: vec![("crm_deer_agh_f_00".into(), bones(&deer)), ("crb_seagull_00".into(), bones(&["SKEL_ROOT", "SKEL_L_Wing"]))] };
        let turned = |list: &[&str]| list.iter().map(|b| track(nyxara_core::hash::joaat(b), animation::ROTATION, 0)).collect::<Vec<_>>();
        assert_eq!(bodies.moves(&turned(&person), false).0.name(), "person");
        assert_eq!(bodies.moves(&turned(&deer), true).0.name(), "animal");
        assert_eq!(bodies.moves(&turned(&["door_l"]), false).0.name(), "thing");
        assert_eq!(bodies.moves(&[track(0, VIEW, 4), track(0, CAMERA_PLACE, 2)], false).0.name(), "camera");
        assert_eq!(bodies.moves(&[track(nyxara_core::hash::joaat("FACIAL_jaw"), EXPRESSION, 2)], false).0.name(), "face");
        // a neon sign, the steering of a vehicle, and a sign that also turns; every clip has a track that says nothing
        let more = track(0, 0x60D0_644C, 4);
        assert_eq!(bodies.moves(&[more, track(2, SLIDES[0], 4)], false).0.name(), "surface");
        let more = track(0, 0x60D0_644C, 4);
        assert_eq!(bodies.moves(&[more, track(7, INPUT, 4)], false).0.name(), "input");
        assert_eq!(bodies.moves(&[track(0, SLIDES[1], 4), track(nyxara_core::hash::joaat("sign"), animation::ROTATION, 0)], false).0.name(), "thing");
        assert_eq!(bodies.moves(&[track(0, 0x60D0_644C, 4)], false).0.name(), "");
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
        assert_eq!(target(&track(root, animation::ROTATION, 0), false).map(|t| t.0), Some(root));
    }
}
