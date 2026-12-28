//! The lamps of the map that are seen from far away. Each area has a map file with a list of their places, one of their
//! colours and one of how bright they are.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::hash::joaat;
use nyxara_core::resource::{value, values};
use nyxara_formats::pso::Layout;

/// The member of a map with the three lists, and the class of the places in the first one.
pub const LAMPS: u32 = 0xB019_9551;
const PLACE: u32 = 0xE2CB_CFD4;
const X: u32 = 0x9303_A5E5;
const Y: u32 = 0x8095_0108;
const Z: u32 = 0xB660_6C9E;
const COLOURS: u32 = 0x9472_0DEC;

pub struct Light {
    pub intensity: f32,
    pub colour: [u8; 3],
    pub place: [f32; 3],
}

/// The lamps of a map file: none if it is about something else.
pub fn read(contents: &[u8], first: usize) -> Result<Vec<Light>> {
    let map = Layout::open(contents, first)?;
    let Some((class, lists)) = map.root().and_then(|(class, root)| map.inner(class, root, LAMPS)) else { return Ok(Vec::new()) };
    let list = |name: u32, width: usize| map.place(class, name).map_or(&[][..], |at| map.list(lists, at, width));
    let size = map.size(PLACE).unwrap_or(0);
    let places = list(joaat("position"), size);
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let [colours, intensities] = [COLOURS, joaat("intensity")].map(|name| list(name, 4));
    let count = places.len() / size;
    ensure!([colours, intensities].iter().all(|list| list.len() == 4 * count), "{count} lamps with {} colours, {} of them bright", colours.len() / 4, intensities.len() / 4);
    let axes = [X, Y, Z].map(|name| map.place(PLACE, name));
    let [Some(x), Some(y), Some(z)] = axes else { return Ok(Vec::new()) };
    places.chunks_exact(size).zip(values::<[u8; 4]>(colours)).zip(values(intensities)).map(|((place, [blue, green, red, _]), intensity)| {
        let axis = |at: usize| value(place, at).context("the place of a lamp");
        Ok(Light { place: [axis(x)?, axis(y)?, axis(z)?], colour: [red, green, blue], intensity })
    }).collect()
}

#[cfg(test)]
mod tests {
    use nyxara_formats::pso::making::{item, Making, Put::*};
    use nyxara_formats::world::lights::*;

    fn map(bright: u16) -> (Vec<u8>, u64) {
        let list = |name: u32, at: u32, item: u16| (name, at, 82, item, 0);
        let lists = [item(5, PLACE), list(joaat("position"), 0, 0), item(0x18, 0), list(COLOURS, 16, 2), item(0x21, 0), list(joaat("intensity"), 32, 4)];
        let head = |block: u32, count: u16| vec![Link(block, 0), Short(count), Short(2), Word(0)];
        Making::default()
            .class(1, 0x40, &[(LAMPS, 0x10, 5, 0, 2)])
            .class(2, 0x30, &lists)
            .class(PLACE, 0x10, &[(X, 0, 0x21, 0, 0), (Y, 4, 0x21, 0, 0), (Z, 8, 0x21, 0, 0)])
            .block(1, &[vec![Raw(vec![0; 16])], head(2, 2), head(3, 2), head(4, bright)].concat())
            .block(PLACE, &[Float(-6810.5), Float(2486.25), Float(41.5), Word(0), Float(1.0), Float(2.0), Float(3.0), Word(0)])
            .block(0x18, &[Word(0xFFFF_F2D8), Word(0xFF01_05FF)])
            .block(0x21, &[Float(80.0), Float(158.0)])
            .resource(1)
    }

    #[test]
    fn lamps_of_a_map() {
        let (file, first) = map(2);
        let lamps: Vec<_> = read(&file, first as usize).unwrap().into_iter().map(|lamp| (lamp.place, lamp.colour, lamp.intensity)).collect();
        assert_eq!(lamps, [([-6810.5, 2486.25, 41.5], [0xFF, 0xF2, 0xD8], 80.0), ([1.0, 2.0, 3.0], [1, 5, 0xFF], 158.0)]);
        let (file, first) = map(1);
        assert!(read(&file, first as usize).is_err());
        let (file, first) = Making::default().class(1, 16, &[]).block(1, &[Raw(vec![0; 16])]).resource(1);
        assert!(read(&file, first as usize).unwrap().is_empty());
    }

    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn lamps_of_an_area_of_the_game() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let area = "levels.rpf/levels/americas/map/environment/island_01/lo_lowlands/lo_rtrk/lo_rtrk_metadata.rpf";
        let archive = ctx.open_archive(&format!("{}/{area}", folder.display())).unwrap();
        let tile = nyxara_formats::shapes::tile_box("n05_w12").unwrap();
        let mut inside = 0;
        for size in ["small", "medium", "large"] {
            let entry = &archive.entries[ctx.find(&archive, &format!("lo_rtrk_metadata_distlodlights_{size}.zmap")).unwrap()];
            let lamps = read(&archive.read(&ctx.exe, entry).unwrap(), entry.first as usize).unwrap();
            // some are off
            assert!(lamps.iter().all(|lamp| lamp.intensity >= 0.0) && lamps.iter().any(|lamp| lamp.intensity > 0.0));
            inside += lamps.iter().filter(|lamp| (tile[0]..tile[2]).contains(&lamp.place[0]) && (tile[1]..tile[3]).contains(&lamp.place[1])).count();
        }
        assert_eq!(inside, 80);
    }
}
