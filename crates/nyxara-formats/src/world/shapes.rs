//! What is invisible in the game's world, made visible: collision shapes and the ways people walk, as plain shapes.
//! `bound.rs` and `navmesh.rs` read them.

use nyxara_core::error::{ensure, Result};
use nyxara_formats::bound::Mesh;
use nyxara_formats::model::{self, Drawable, Geometry};
use nyxara_formats::navmesh::{Navmesh, ROAD};

/// Triangles of one colour.
pub struct Part {
    pub colour: [u8; 4],
    pub indices: Vec<u32>,
    pub positions: Vec<[f32; 3]>,
    pub name: String,
}

/// The box of the map square called `name`: west, south, east and north edge. A square has 512 m and is called by its
/// distance from the middle of the map, counted from 1: `n05_w12` is the fifth to the north and the twelfth to the west.
pub fn tile_box(name: &str) -> Option<[f32; 4]> {
    const SIDE: f32 = 512.0;
    let edge = |text: &str, ways: [char; 2]| {
        let digits = text.strip_prefix(ways).filter(|digits| digits.len() == 2 && digits.bytes().all(|digit| digit.is_ascii_digit()))?;
        let number = digits.parse::<u8>().ok().filter(|&number| number > 0)?;
        let number = f32::from(number);
        Some(SIDE * if text.starts_with(ways[0]) { number - 1.0 } else { -number })
    };
    let (row, column) = name.split_once('_')?;
    let (south, west) = (edge(row, ['n', 's'])?, edge(column, ['e', 'w'])?);
    Some([west, south, west + SIDE, south + SIDE])
}

/// A colour for the part with this number, another one than its neighbours have.
pub fn palette(number: usize) -> [u8; 4] {
    const COLOURS: [u32; 8] = [0xD6A05C, 0x78AA6E, 0x6E96C8, 0xC8788C, 0xAA8CC8, 0xD2C86E, 0x6EBEB4, 0xB4B4B4];
    let [_, red, green, blue] = COLOURS[number % COLOURS.len()].to_be_bytes();
    [red, green, blue, 255]
}

/// The meshes of a collision file, in colours from the one with number `first` on.
pub fn collision(name: &str, meshes: Vec<Mesh>, first: usize) -> Vec<Part> {
    let part = |(number, mesh): (usize, Mesh)| Part {
        name: format!("{name}_{number}"),
        indices: mesh.triangles.into_flattened(),
        positions: mesh.positions,
        colour: palette(first + number),
    };
    meshes.into_iter().enumerate().map(part).collect()
}

pub fn navmesh(name: String, mesh: Navmesh, colour: [u8; 4]) -> Part {
    let fan = |corners: &Vec<u32>| {
        let first = corners.first().copied().unwrap_or(0);
        corners.windows(2).skip(1).flat_map(|side| [first, side[0], side[1]]).collect::<Vec<u32>>()
    };
    Part { name, indices: mesh.polygons.iter().flat_map(fan).collect(), positions: mesh.positions, colour }
}

/// The same with a part for each sort of polygons, called after its flags. Roads are blue-grey and all else has warmer colours.
pub fn navmesh_sorts(name: &str, mesh: Navmesh) -> Vec<Part> {
    let sorts = mesh.sorts();
    sorts.into_keys().enumerate().map(|(number, flags)| {
        let polygons = mesh.polygons.iter().zip(&mesh.flags).filter(|polygon| *polygon.1 == flags).map(|polygon| polygon.0.clone()).collect();
        // only the corners that this sort has
        let mut own = Navmesh { polygons, ..Navmesh::default() };
        let mut places = std::collections::HashMap::new();
        for corner in own.polygons.iter_mut().flatten() {
            *corner = *places.entry(*corner).or_insert_with(|| { own.positions.push(mesh.positions[*corner as usize]); own.positions.len() as u32 - 1 });
        }
        let is_road = flags & ROAD != 0;
        let shade = 90 + (number % 5) as u8 * 12;
        let colour = if is_road { [shade - 20, shade, shade + 40, 255] } else { palette([0, 1, 5][number % 3]) };
        navmesh(format!("{name}_{}_{flags:08x}", if is_road { "road" } else { "way" }), own, colour)
    }).collect()
}

/// The parts as a glTF file.
pub fn glb(name: &str, parts: Vec<Part>) -> Result<Vec<u8>> {
    let drawable = |part: Part| Drawable {
        name: part.name,
        geometries: vec![Geometry { positions: part.positions, indices: part.indices, ..Default::default() }],
        // a model's colours are pictures, which go by numbers: here the number is the colour of a picture with one pixel
        diffuse: vec![Some(u32::from_le_bytes(part.colour).into())],
        ..Default::default()
    };
    let drawables: Vec<Drawable> = parts.into_iter().filter(|part| !part.indices.is_empty()).map(drawable).collect();
    ensure!(!drawables.is_empty(), "there is no shape in this file");
    model::glb(name, &drawables, &mut |colour| nyxara_formats::picture::png_file(1, 1, png::ColorType::Rgba, &(colour as u32).to_le_bytes()).ok())
}

#[cfg(test)]
mod tests {
    use nyxara_formats::world::shapes::*;

    #[test]
    fn squares_of_the_map() {
        // the first tiles meet at the zero point, each on its own side
        for (tile, corner) in [("n01_e01", [0.0, 0.0]), ("s01_w01", [-512.0, -512.0]), ("n03_w02", [-1024.0, 1024.0]), ("s10_e20", [9728.0, -5120.0])] {
            assert_eq!(tile_box(tile), Some([corner[0], corner[1], corner[0] + 512.0, corner[1] + 512.0]), "{tile}");
        }
        for other in ["", "n05", "n5_w12", "x05_w12", "n00_w12", "w12_n05", "n05_w12_lod", "n+5_w12"] {
            assert_eq!(tile_box(other), None, "{other}");
        }
    }

    #[test]
    fn shapes_become_files() {
        let mesh = Navmesh { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], polygons: vec![vec![0, 1, 2, 3], vec![1, 2]], ..Default::default() };
        let part = navmesh("way".into(), mesh, palette(9));
        assert_eq!((&part.indices[..], part.colour), (&[0, 1, 2, 0, 2, 3][..], [0x78, 0xAA, 0x6E, 255]));
        assert!(glb("way", vec![part]).unwrap().starts_with(b"glTF"));
        assert!(glb("nothing", Vec::new()).is_err());

        let positions = (0..6).map(|x| [x as f32, 0.0, 0.0]).collect();
        let parts = navmesh_sorts("way", Navmesh { positions, polygons: vec![vec![0, 1, 2], vec![3, 4, 5]], flags: vec![ROAD, 1], ..Default::default() });
        assert_eq!(parts.iter().map(|part| (&part.name[..], part.positions[0][0], &part.indices[..])).collect::<Vec<_>>(), [("way_way_00000001", 3.0, &[0, 1, 2][..]), ("way_road_00002000", 0.0, &[0, 1, 2])]);
    }
}
