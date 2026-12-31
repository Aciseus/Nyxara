//! Makes a small game folder in which everything is invented, to try Nyxara on: models, a weapon with parts, a map file, data, a table, a
//! film, a picture and a height map. `cargo run -p nyxara-engine --example made_up_game -- <the game's program> <new folder> [files]`.
//! With a number of files there is also a folder with that many small ones, for trying long lists.
//!
//! Only the program is the player's own: file types and keys come from it. It is copied, and nothing else of the game is read.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::exe::Exe;
use nyxara_core::hash::{joaat, joaat_exact, name64};
use nyxara_core::rpf::Archive;
use nyxara_core::table::{COLUMN, HEADER, NAME, PLACE, RESOURCE_PLACE};
use nyxara_core::write::{self, Change};
use nyxara_formats::model::{making, Bone};
use nyxara_formats::pso::making::{Making, Put};
use nyxara_formats::{heightmap, places, rbf};
use std::path::{Path, PathBuf};

fn bone(name: &str, parent: Option<usize>, translation: [f32; 3]) -> Bone {
    let mut inverse_bind = [0.0; 16];
    (0..4).for_each(|at| inverse_bind[5 * at] = 1.0);
    Bone { name: name.into(), hash: joaat(name), parent, under: 0, translation, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], inverse_bind }
}

/// A model of one square with these points for parts, and the length of its first block.
fn model(points: &[(&str, [f32; 3])]) -> (Vec<u8>, usize) {
    let mut one = making::one(making::square());
    if !points.is_empty() {
        one.bones = std::iter::once(bone("Root", None, [0.0; 3])).chain(points.iter().map(|(name, at)| bone(name, Some(0), *at))).collect();
    }
    making::file(&[one], &[])
}

/// A map file that places these models, by their names.
fn map(things: &[(&str, [f32; 3])]) -> (Vec<u8>, usize) {
    const MAP: u32 = 0xD359_3FA6;
    let entity: &[_] = &[(1, 0x08, 23, 0, 0), (2, 0x10, 0x34, 0, 0), (3, 0x38, 0x32, 0, 0), (4, 0x44, 0x4A, 0, 0), (5, 0x54, 0x21, 0, 0), (6, 0x58, 0x21, 0, 0), (7, 0x60, 0x21, 0, 0), (8, 0x64, 0x21, 0, 0), (9, 0x7E, 0x60, 0, 0)];
    let fields: &[_] = &[(0x100, 0, 7, 0, places::ENTITY), (0x41, 0xD0, 0x52, 0, 0)];
    let (mut root, mut list, mut all) = (vec![0u8; 0x140], Vec::new(), Vec::new());
    for (number, (name, place)) in things.iter().enumerate() {
        let mut one = vec![0u8; 0x80];
        let mut put = |at: usize, value: [u8; 4]| one[at..at + 4].copy_from_slice(&value);
        let model = name64(name).to_le_bytes();
        put(0x08, model[..4].try_into().unwrap());
        put(0x0C, model[4..].try_into().unwrap());
        put(0x1C, 1f32.to_le_bytes());
        (0..3).for_each(|axis| put(0x38 + 4 * axis, place[axis].to_le_bytes()));
        put(0x44, joaat(name).to_le_bytes());
        for (at, value) in [(0x54, 1.0f32), (0x58, 1.0), (0x60, 200.0)] { put(at, value.to_le_bytes()); }
        list.extend((2u64 | ((number * 0x80) as u64) << 20).to_le_bytes());
        all.extend(one);
    }
    let count = (things.len() as u16).to_le_bytes();
    root[0xD0..0xD8].copy_from_slice(&3u64.to_le_bytes());
    root[0xD8..0xDA].copy_from_slice(&count);
    root[0xDA..0xDC].copy_from_slice(&count);
    let made = Making::default().class(MAP, 0x140, fields).class(places::ENTITY, 0x80, entity).choices(0x77, &[(0, 1)]);
    let (file, first) = made.block(MAP, &[Put::Raw(root)]).block(places::ENTITY, &[Put::Raw(all)]).block(0x10, &[Put::Raw(list)]).resource(1);
    (file, first as usize)
}

/// Two pictures without sound.
fn film() -> Vec<u8> {
    let numbers: [u32; 10] = [88, 2, 20, 2, 1280, 720, 30, 1, 0, 0];
    let mut film = b"KB2n".to_vec();
    film.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
    film.extend([7; 4]);
    film.extend([61u32, 80, 96].iter().flat_map(|place| place.to_le_bytes()));
    film.extend((film.len()..96).map(|at| (at * 151) as u8));
    film
}

/// A hill, 16 squares wide.
fn heights() -> Vec<u8> {
    let side = 16u16;
    let height = |x: u16, y: u16| (255.0 - 14.0 * f32::from(x.abs_diff(8)).hypot(f32::from(y.abs_diff(8)))) as u8;
    let mut map = b"PAMH\x01\0\0\0".to_vec();
    map.extend(1u32.to_le_bytes());
    map.extend([side.to_le_bytes(), side.to_le_bytes()].concat());
    map.extend([0f32, 0.0, 0.0, 8.0, 8.0, 255.0].iter().flat_map(|number| number.to_le_bytes()));
    let rows: Vec<u8> = (0..side).flat_map(|y| [[0, 0], side.to_le_bytes(), (side * y).to_le_bytes(), [0, 0]].concat()).collect();
    let squares: Vec<u8> = (0..side).flat_map(|y| (0..side).map(move |x| (x, y))).map(|(x, y)| height(x, y)).collect();
    map.extend(((rows.len() + 2 * squares.len()) as u32).to_le_bytes());
    [map, rows, squares.clone(), squares].concat()
}

/// An archive with files that have two blocks, as models and maps do. An archive without any gives no pattern for them, so its table is
/// written here.
fn resources(exe: &Exe, path: &Path, files: Vec<(&str, (Vec<u8>, usize))>) -> Result<()> {
    let count = files.len();
    let even = |length: usize| length.next_multiple_of(16);
    let table = even((HEADER + 2 * COLUMN + 2 * count).next_multiple_of(8) + (8 + 20) * count);
    let (mut names, mut places, mut contents) = (Vec::new(), Vec::new(), Vec::new());
    for (name, (mut file, first)) in files {
        let (hash, kind, _) = write::naming(exe, name);
        ensure!(first % 16 == 0, "{name}: a first block of an odd size");
        file.resize(even(file.len()), 0);
        names.extend(hash.to_le_bytes());
        for number in [first, file.len() - first, file.len() / 16, (table + contents.len()) / 16] { places.extend((number as u32).to_le_bytes()); }
        places.extend([kind.with_context(|| format!("{name}: the game has no such type"))?, 0, 0, 0]);
        contents.extend(file);
    }
    let mut out = b"\0".repeat(HEADER);
    out[..4].copy_from_slice(&nyxara_core::rpf::MAGIC);
    (out[0x19], out[0x20], out[0x24], out[0x2C], out[0x2D]) = (nyxara_core::platform::XBOX_SERIES.letter, 2, count as u8, 1, 1);
    for (hash, width, from) in [(NAME, 8u16, 0), (RESOURCE_PLACE, 20, 8 * count)] {
        out.extend(hash.to_le_bytes());
        out.extend([count as u32, from as u32].map(u32::to_le_bytes).concat());
        out.extend([width, 0, 0, 0].map(u16::to_le_bytes).concat());
    }
    // for each file, which value of each column it has
    out.extend((0..2 * count).map(|number| (number / 2) as u8));
    out.resize(out.len().next_multiple_of(8), 0);
    out.extend([names, places].concat());
    out.resize(even(out.len()), 0);
    ensure!(out.len() == table, "a table of {} bytes, and not {table}", out.len());
    for at in [4, 8] { out[at..at + 4].copy_from_slice(&(table as u32).to_le_bytes()); }
    out.extend(contents);
    std::fs::write(path, out).with_context(|| format!("writing {}", path.display()))
}

fn archive(exe: &Exe, path: &Path, files: Vec<(&str, Vec<u8>)>) -> Result<()> {
    let empty = path.with_extension("empty");
    write::empty_archive(&empty, &[(NAME, 8), (PLACE, 24)]);
    let changes = files.into_iter().map(|(name, bytes)| {
        let (name, kind, short) = write::naming(exe, name);
        Change { name, short, kind, bytes, first: None, raw: kind == Some(0) }
    }).collect();
    let mut made = Vec::new();
    write::rebuild(exe, &Archive::open(exe, &empty)?, changes, &mut made)?;
    std::fs::remove_file(&empty)?;
    std::fs::write(path, made).with_context(|| format!("writing {}", path.display()))
}

fn main() -> Result<()> {
    let mut words = std::env::args_os().skip(1);
    let (program, folder) = words.next().zip(words.next()).map(|(program, folder)| (PathBuf::from(program), PathBuf::from(folder))).context("made_up_game <the game's program> <new folder> [files]")?;
    let many: usize = words.next().map_or(Ok(0), |count| count.to_string_lossy().parse()).context("how many files?")?;
    ensure!(!folder.exists(), "{} is there already", folder.display());
    let exe = Exe::load(&program)?;
    std::fs::create_dir_all(&folder)?;
    std::fs::copy(&program, folder.join(program.file_name().context("the program has no name")?))?;
    let data = Making::default().class(joaat("CThing"), 8, &[(joaat_exact("fSpeed"), 0, 33, 0, 0), (joaat("other"), 4, 21, 0, 0)]).block(joaat("CThing"), &[Put::Float(1.5), Put::Word(joaat("sport"))]).file(1);
    let table = rbf::apply("<rbf version=\"1\"><Lines><Line content=\"vec2v_array\"><rbf-points>1, 2</rbf-points></Line></Lines></rbf>")?;
    resources(&exe, &folder.join("models.rpf"), vec![
        ("box_blue.zdr", model(&[])),
        ("box_red.zdr", model(&[])),
        ("w_x_01.zdr", model(&[("WAP_Barrel", [1.0, 0.0, 0.0]), ("WAP_Stock", [-1.0, 0.0, 0.0])])),
        ("w_x_01_barrel_01.zdr", model(&[("WAP_Muzzle", [1.0, 0.0, 0.0])])),
        ("w_x_01_barrel_02.zdr", model(&[("WAP_Muzzle", [2.0, 0.0, 0.0])])),
        ("w_x_01_muzzle_01.zdr", model(&[])),
        ("w_x_01_stock_01.zdr", model(&[])),
        ("square.zmap", map(&[("box_blue", [0.0, 0.0, 0.0]), ("box_red", [4.0, 0.0, 0.0]), ("box_blue", [0.0, 4.0, 1.0]), ("not_there", [9.0, 9.0, 9.0])])),
    ])?;
    archive(&exe, &folder.join("data.rpf"), vec![
        ("data/thing", data),
        ("data/lines", table),
        ("data/world", heights()),
        ("movies/intro.bk2", film()),
        ("pictures/hill.png", heightmap::HeightMap::read(&heights())?.land(heightmap::Side::Highest)?),
        ("text/names.txt", b"fSpeed sport CThing other box_blue box_red w_x_01".to_vec()),
    ])?;
    if many > 0 {
        let names: Vec<String> = (0..many).map(|number| format!("notes/note_{number:06}.txt")).collect();
        archive(&exe, &folder.join("many.rpf"), names.iter().map(|name| (&name[..], format!("This is {name}").into_bytes())).collect())?;
        // not real ones, but the list of weapons goes by names
        let names: Vec<String> = (0..many / 10).map(|number| format!("w_many_{number:05}.zdr")).collect();
        archive(&exe, &folder.join("weapons.rpf"), names.iter().map(|name| (&name[..], name.clone().into_bytes())).collect())?;
    }
    println!("{}", folder.display());
    Ok(())
}
