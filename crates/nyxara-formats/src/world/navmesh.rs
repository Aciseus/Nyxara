//! The ways people can walk (type 79, `.znv`): polygons on a square of 128 m, called `navmesh[x][y]`.
//!
//! The header leads to the box of the square (+0xA0: lowest corner, then at +0x10 the highest) and to lists of
//! corners (+0x70: three u16 each, from one side of the box to the other), corner numbers (+0x80: u16) and polygons
//! (+0x98: 44 bytes each; its u32 at +4 has the first of its corner numbers, and in the lowest four bits how many, and its
//! u32 at +0x18 says what it is). Which square it is, u32 +0xC8 says.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{value, values, Resource};
use std::collections::BTreeMap;

/// The bit of polygons that are road.
pub const ROAD: u32 = 0x2000;

#[derive(Debug, Default)]
pub struct Navmesh {
    /// The numbers of each polygon's corners, around it.
    pub polygons: Vec<Vec<u32>>,
    pub positions: Vec<[f32; 3]>,
    /// What each polygon is, bit by bit. Of these only `ROAD` is known.
    pub flags: Vec<u32>,
    /// The number of the square.
    pub area: u32,
    /// The lowest and the highest corner of its box.
    pub limits: [[f32; 3]; 2],
}

impl Navmesh {
    /// How many polygons have each set of flags.
    pub fn sorts(&self) -> BTreeMap<u32, usize> {
        self.flags.iter().fold(BTreeMap::new(), |mut sorts, flags| { *sorts.entry(*flags).or_default() += 1; sorts })
    }
}

/// The items of the list that the address at `at` leads to, without gaps. A list is cut into pages: it has the number
/// of items (u32 +0x08), of pages (u32 +0x20) and the address of their table (+0x10), 16 bytes a page: address, items.
fn joined(file: &Resource, at: usize, item: usize) -> Result<Vec<u8>> {
    let mut all = Vec::new();
    let Some(list) = file.pointer(at)? else { return Ok(all) };
    if let Some(table) = file.pointer(list + 0x10)? {
        for page in file.list::<[u32; 4]>(table, file.get::<u32>(list + 0x20)? as usize)? {
            if let Some(place) = file.locate(u64::from(page[1]) << 32 | u64::from(page[0]))? {
                all.extend(file.part(place, page[2] as usize * item)?);
            }
        }
        ensure!(all.len() == file.get::<u32>(list + 8)? as usize * item, "the list at 0x{list:X} is not complete");
    }
    Ok(all)
}

pub fn read(bytes: &[u8], first: usize) -> Result<Navmesh> {
    let file = Resource::new(bytes, first);
    let limits = file.target(0xA0)?;
    let (low, high) = (file.get::<[f32; 3]>(limits)?, file.get::<[f32; 3]>(limits + 0x10)?);
    let place = |corner: [u16; 3]| std::array::from_fn(|axis| low[axis] + f32::from(corner[axis]) / 65535.0 * (high[axis] - low[axis]));
    let positions: Vec<[f32; 3]> = values(&joined(&file, 0x70, 6)?).map(place).collect();
    let numbers: Vec<u16> = values(&joined(&file, 0x80, 2)?).collect();
    let polygon = |polygon: &[u8]| {
        let place = value::<u32>(polygon, 4)? as usize;
        let corners = numbers.get(place >> 4..(place >> 4) + (place & 0xF))?;
        corners.iter().map(|&corner| (usize::from(corner) < positions.len()).then_some(corner.into())).collect()
    };
    let stored = joined(&file, 0x98, 44)?;
    let flags = stored.chunks_exact(44).map(|polygon| value(polygon, 0x18).unwrap()).collect();
    let polygons = stored.chunks_exact(44).map(polygon).collect::<Option<_>>().context("a polygon has corners that are not there")?;
    Ok(Navmesh { positions, polygons, flags, area: file.get(0xC8)?, limits: [low, high] })
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::{floats, shorts, Put};
    use nyxara_formats::world::navmesh::*;

    #[test]
    fn a_triangle_reads() {
        let mut file = vec![0; 0x400];
        // the description of a list, its only page, and where the items of the page are
        for (at, list, count, items) in [(0x70, 0x100, 3u32, 0x200), (0x80, 0x140, 3, 0x220), (0x98, 0x180, 1, 0x240)] {
            file.put_address(at, list);
            file.put(list + 8, count.to_le_bytes());
            file.put_address(list + 0x10, list + 0x30);
            file.put(list + 0x20, 1u32.to_le_bytes());
            file.put_address(list + 0x30, items);
            file.put(list + 0x38, count.to_le_bytes());
        }
        file.put_address(0xA0, 0x300);
        file.put(0x300, floats(&[-128.0, 0.0, 5.0, 0.0, 0.0, 128.0, 15.0]));
        file.put(0x200, shorts(&[0, 0, 0, -1, 0, -1, 0, -1, 0]));
        file.put(0x220, shorts(&[2, 1, 0]));
        file.put(0x244, 3u32.to_le_bytes());
        file.put(0x258, (ROAD | 1).to_le_bytes());
        file.put(0xC8, 77u32.to_le_bytes());
        let mesh = read(&file, 0x400).unwrap();
        assert_eq!(mesh.positions, [[-128.0, 0.0, 5.0], [0.0, 0.0, 15.0], [-128.0, 128.0, 5.0]]);
        assert_eq!(mesh.polygons, [[2, 1, 0]]);
        assert_eq!((mesh.sorts(), mesh.area, mesh.limits[1]), (BTreeMap::from([(0x2001, 1)]), 77, [0.0, 128.0, 15.0]));
        file.put(0x222, shorts(&[3]));
        assert!(read(&file, 0x400).is_err());
        file.put(0x108, 4u32.to_le_bytes());
        assert!(read(&file, 0x400).unwrap_err().to_string().contains("not complete"));
    }

    /// The squares of one archive of the game: each lies where its number says, and each polygon in the box it has
    /// itself (at +0x0C, whole metres).
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=... cargo test --release -- --ignored"]
    fn real_squares_read() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let archive = ctx.open_archive(&folder.join("navmeshes.rpf/levels/americas/navmeshes/navmeshes4.rpf").to_string_lossy()).unwrap();
        for entry in archive.entries.iter().filter(|entry| entry.kind == Some(79)) {
            let bytes = archive.read(&ctx.exe, entry).unwrap();
            let file = Resource::new(&bytes, entry.first as usize);
            let mesh = read(&bytes, file.first).unwrap();
            let number = file.get::<u32>(0xC8).unwrap();
            let corner = [number % 512, number / 512].map(|square| square as f32 * 128.0 - 32768.0);
            assert_eq!(file.get::<[f32; 2]>(file.target(0xA0).unwrap()).unwrap(), corner);
            for (polygon, stored) in mesh.polygons.iter().zip(joined(&file, 0x98, 44).unwrap().chunks_exact(44)) {
                let limits: [i16; 6] = value(stored, 0x0C).unwrap();
                for &at in polygon {
                    let inside = |axis: usize| (f32::from(limits[2 * axis]) - 1.0..=f32::from(limits[2 * axis + 1]) + 1.0).contains(&mesh.positions[at as usize][axis]);
                    assert!((0..3).all(inside));
                }
            }
        }
    }
}
