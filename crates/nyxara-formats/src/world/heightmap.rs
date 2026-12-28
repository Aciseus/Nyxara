//! The height of the ground: the highest and the lowest place in each cell of a square of the map.
//!
//! There are two forms. The one in use (type 105, `.zhdat`) has `PAMH`, u32 +0x08 with the lowest bit set if the heights are kept
//! in rows, u16 +0x0C and +0x0E the cells across and up, +0x10 the lowest and the highest corner of the box, u32 +0x28 the bytes
//! behind the header, which has 0x2C. The map's squares of 512 m have cells of 8 m, and one for the whole map has cells of 128 m.
//! The older one has `MHIU`, u16 +0x06 the cells across, u32 +0x08 those up, the box at +0x0C, u32 +0x24 the bytes behind the
//! header, and u8 +0x28 the height of all cells that no row has: the sea.
//!
//! Behind either header are 8 bytes for each row, from the south: u16 its first cell, u16 how many there are, i32 where the row
//! would start if it had all cells from the first one of the map on. Then come the highest places of all rows and, in the form in
//! use, the lowest ones, a byte each: from 0, the bottom of the box, to 255, its top.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::{value, Resource};
use nyxara_formats::picture::png_file;
use png::{BitDepth, ColorType};

const HEAD: usize = 0x2C;

/// Heights in metres, row by row from the south.
#[derive(Clone, Debug, PartialEq)]
pub struct HeightMap {
    pub across: usize,
    pub up: usize,
    /// The box: x, y and z of the lowest corner and of the highest one.
    pub low: [f32; 3],
    pub high: [f32; 3],
    pub highest: Vec<f32>,
    /// Empty for the older form, which has the highest places only.
    pub lowest: Vec<f32>,
    /// Which cells the file says something about.
    pub known: Vec<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Highest,
    Lowest,
}

pub fn is_one(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PAMH") || bytes.starts_with(b"MHIU")
}

impl HeightMap {
    pub fn read(bytes: &[u8]) -> Result<HeightMap> {
        let file = Resource::new(bytes, bytes.len());
        let older = bytes.starts_with(b"MHIU");
        ensure!(is_one(bytes), "this is no height map");
        let (across, up, corners, length, sea) = if older {
            (file.get::<u16>(6)?.into(), file.get::<u32>(8)? as usize, file.get::<[f32; 6]>(0xC)?, file.get::<u32>(0x24)?, Some(file.get::<u8>(0x28)?))
        } else {
            ensure!(file.get::<u32>(8)? & 1 == 1, "a height map without rows");
            let [across, up] = file.get::<[u16; 2]>(0xC)?.map(usize::from);
            (across, up, file.get::<[f32; 6]>(0x10)?, file.get::<u32>(0x28)?, None)
        };
        let [west, south, bottom, east, north, top] = corners;
        let (rows, heights) = file.part(HEAD, length as usize)?.split_at_checked(8 * up).context("a height map that ends too early")?;
        ensure!(across * up <= 1 << 26, "a height map with {across} x {up} cells");
        let sides: Vec<&[u8]> = if older { vec![heights] } else { heights.chunks((heights.len() / 2).max(1)).take(2).collect() };
        let metres = |byte: u8| bottom + f32::from(byte) / 255.0 * (top - bottom);
        let mut planes = vec![vec![sea.map_or(bottom, metres); across * up]; sides.len()];
        let mut known = vec![false; across * up];
        // the rows follow each other without gaps, so where one starts is known twice
        let mut next = 0;
        for (number, row) in rows.chunks_exact(8).enumerate() {
            let [first, count] = value::<[u16; 2]>(row, 0).unwrap().map(usize::from);
            if count == 0 {
                continue;
            }
            let given = i64::from(value::<u32>(row, 4).unwrap() as i32);
            let start = if given == next as i64 { next } else { usize::try_from(given + first as i64).context("a row that starts before the heights")? };
            ensure!(first + count <= across, "a row longer than the map");
            let place = number * across + first;
            for (plane, side) in planes.iter_mut().zip(&sides) {
                let heights = side.get(start..start + count).context("a row without heights")?;
                plane[place..place + count].iter_mut().zip(heights).for_each(|(cell, byte)| *cell = metres(*byte));
            }
            known[place..place + count].fill(true);
            next = start + count;
        }
        let mut planes = planes.into_iter();
        Ok(HeightMap { across, up, low: [west, south, bottom], high: [east, north, top], highest: planes.next().unwrap_or_default(), lowest: planes.next().unwrap_or_default(), known })
    }

    fn plane(&self, side: Side) -> &[f32] {
        if side == Side::Lowest && !self.lowest.is_empty() { &self.lowest } else { &self.highest }
    }

    /// How wide and how deep a cell is, in metres.
    pub fn cell(&self) -> [f32; 2] {
        [(self.high[0] - self.low[0]) / self.across as f32, (self.high[1] - self.low[1]) / self.up as f32]
    }

    /// Where in the cells a place of the world is; None outside of the map.
    fn place(&self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let cell = self.cell();
        let place = [(x - self.low[0]) / cell[0], (y - self.low[1]) / cell[1]];
        (place[0] >= 0.0 && place[1] >= 0.0 && place[0] <= self.across as f32 && place[1] <= self.up as f32).then_some(place)
    }

    /// The height in the cell at a place of the world. None where the map says nothing.
    pub fn at(&self, side: Side, place: [f32; 2]) -> Option<f32> {
        let [column, row] = self.place(place)?;
        let cell = (row as usize).min(self.up - 1) * self.across + (column as usize).min(self.across - 1);
        self.known[cell].then(|| self.plane(side)[cell])
    }

    /// The same as if the ground went evenly from the middle of one cell to the next. Cells of which nothing is known do not count.
    pub fn between(&self, side: Side, place: [f32; 2]) -> Option<f32> {
        let [column, row] = self.place(place)?.map(|place| place - 0.5);
        let plane = self.plane(side);
        let (mut sum, mut share) = (0.0, 0.0);
        for (down, right) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let near = |place: f32, step: usize, most: usize| {
                let first = place.floor();
                let part = place - first;
                ((first + step as f32).clamp(0.0, (most - 1) as f32) as usize, if step == 0 { 1.0 - part } else { part })
            };
            let ((row, tall), (column, wide)) = (near(row, down, self.up), near(column, right, self.across));
            let cell = row * self.across + column;
            if self.known[cell] {
                sum += plane[cell] * tall * wide;
                share += tall * wide;
            }
        }
        (share > 1e-6).then(|| sum / share)
    }

    /// The cells from north to south, as pictures have them.
    fn from_north(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.up).rev().flat_map(|row| row * self.across..(row + 1) * self.across)
    }

    /// From 0 at the bottom of the box to 1 at its top.
    fn share(&self, height: f32) -> f32 {
        ((height - self.low[2]) / (self.high[2] - self.low[2]).max(1e-6)).clamp(0.0, 1.0)
    }

    /// A grey picture, north at the top. Cells of which nothing is known are black.
    pub fn grey(&self, side: Side) -> Result<Vec<u8>> {
        let plane = self.plane(side);
        let pixels: Vec<u8> = self.from_north().map(|cell| if self.known[cell] { (self.share(plane[cell]) * 255.0).round() as u8 } else { 0 }).collect();
        png_file(self.across as u32, self.up as u32, ColorType::Grayscale, &pixels)
    }

    /// The same with 16 bits, which map editors read as heights: 0 is the bottom of the box and 65535 its top.
    pub fn deep(&self, side: Side) -> Result<Vec<u8>> {
        let plane = self.plane(side);
        let pixels: Vec<u8> = self.from_north().flat_map(|cell| ((self.share(plane[cell]) * 65535.0).round() as u16).to_be_bytes()).collect();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.across as u32, self.up as u32);
        encoder.set_color(ColorType::Grayscale);
        encoder.set_depth(BitDepth::Sixteen);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(out)
    }

    /// A picture of the land as on a map: green below, brown and white above, with light from the north-west, and the sea blue.
    pub fn land(&self, side: Side) -> Result<Vec<u8>> {
        const COLOURS: [(f32, [f32; 3]); 5] = [(0.0, [196.0, 190.0, 150.0]), (8.0, [112.0, 146.0, 92.0]), (60.0, [150.0, 150.0, 100.0]), (180.0, [146.0, 120.0, 96.0]), (400.0, [240.0, 240.0, 244.0])];
        const SEA: [f32; 3] = [58.0, 96.0, 132.0];
        let (plane, [wide, deep]) = (self.plane(side), self.cell());
        let height = |row: usize, column: usize| plane[row * self.across + column];
        let pixels: Vec<u8> = self.from_north().flat_map(|cell| {
            let (row, column) = (cell / self.across, cell % self.across);
            if !self.known[cell] || plane[cell] <= 0.0 {
                return SEA.map(|part| part as u8);
            }
            let (left, right) = (column.saturating_sub(1), (column + 1).min(self.across - 1));
            let (below, above) = (row.saturating_sub(1), (row + 1).min(self.up - 1));
            let east = (height(row, right) - height(row, left)) / (wide * (right - left).max(1) as f32);
            let north = (height(above, column) - height(below, column)) / (deep * (above - below).max(1) as f32);
            // the light comes from the north-west, half as high as it is far
            let light = (1.0 + east - north) / (1.0 + east * east + north * north).sqrt() / 3f32.sqrt();
            let bright = (0.45 + 0.95 * light.max(0.0)).min(1.25);
            let place = COLOURS.windows(2).find(|two| plane[cell] <= two[1].0);
            let colour = place.map_or(COLOURS[4].1, |two| {
                let part = ((plane[cell] - two[0].0) / (two[1].0 - two[0].0)).clamp(0.0, 1.0);
                std::array::from_fn(|at| two[0].1[at] + part * (two[1].1[at] - two[0].1[at]))
            });
            colour.map(|part| (part * bright).clamp(0.0, 255.0) as u8)
        }).collect();
        png_file(self.across as u32, self.up as u32, ColorType::Rgb, &pixels)
    }

    /// How many cells the file says something about: of two maps of the same place the one with more is the better one.
    pub fn full(&self) -> usize {
        self.known.iter().filter(|known| **known).count()
    }

    /// One map of many squares that lie beside each other and have cells of the same size.
    pub fn joined(maps: &[HeightMap]) -> Result<HeightMap> {
        let cell = maps.first().context("there is no height map")?.cell();
        let same = |map: &&HeightMap| (0..2).all(|axis| (map.cell()[axis] - cell[axis]).abs() < 0.01 * cell[axis]);
        ensure!(maps.iter().all(|map| same(&map)), "the height maps have cells of different sizes");
        let corner = |of: fn(&HeightMap) -> [f32; 3], pick: fn(f32, f32) -> f32| maps.iter().map(of).reduce(|a, b| std::array::from_fn(|axis| pick(a[axis], b[axis]))).unwrap();
        let (low, high) = (corner(|map| map.low, f32::min), corner(|map| map.high, f32::max));
        let [across, up] = [0, 1].map(|axis| ((high[axis] - low[axis]) / cell[axis]).round() as usize);
        ensure!(across * up <= 1 << 26, "the height maps lie too far from each other: together they would have {across} x {up} cells");
        let both = maps.iter().all(|map| !map.lowest.is_empty());
        let empty = vec![low[2]; across * up];
        let mut all = HeightMap { across, up, low, high, lowest: if both { empty.clone() } else { Vec::new() }, highest: empty, known: vec![false; across * up] };
        for map in maps {
            let [right, north] = [0, 1].map(|axis| ((map.low[axis] - low[axis]) / cell[axis]).round() as usize);
            for at in (0..map.known.len()).filter(|at| map.known[*at]) {
                let to = (north + at / map.across) * across + right + at % map.across;
                if to < all.known.len() {
                    all.highest[to] = map.highest[at];
                    if both { all.lowest[to] = map.lowest[at]; }
                    all.known[to] = true;
                }
            }
        }
        Ok(all)
    }
}

/// The best map of each sort in these: the squares joined to one, the one of the whole map, and the fullest of the older ones.
/// Each has a name for its files.
pub fn best(maps: Vec<HeightMap>) -> Result<Vec<(&'static str, HeightMap)>> {
    let (older, new): (Vec<HeightMap>, Vec<HeightMap>) = maps.into_iter().partition(|map| map.lowest.is_empty());
    let fine = new.iter().map(|map| map.cell()[0]).fold(f32::INFINITY, f32::min);
    let (squares, whole): (Vec<HeightMap>, Vec<HeightMap>) = new.into_iter().partition(|map| map.cell()[0] < fine * 1.5);
    let mut all = Vec::new();
    if !squares.is_empty() { all.push(("world", HeightMap::joined(&squares)?)); }
    for (called, list) in [("overview", whole), ("older", older)] {
        all.extend(list.into_iter().max_by_key(HeightMap::full).map(|map| (called, map)));
    }
    if all.is_empty() { bail!("there is no height map here") }
    Ok(all)
}

/// The highest places as a grey picture, north at the top. Cells without a height are black.
pub fn picture(bytes: &[u8]) -> Result<Vec<u8>> {
    HeightMap::read(bytes)?.grey(Side::Highest)
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::{floats, shorts, Put};
    use nyxara_formats::world::heightmap::*;

    /// A square whose south-western corner is at `low`: 2 cells across and 3 up, and one cell of them is not known.
    fn square(low: [f32; 2]) -> Vec<u8> {
        let mut file = vec![0; HEAD];
        file.put(0, b"PAMH\x01");
        file.put(8, [1]);
        file.put(0xC, shorts(&[2, 3]));
        file.put(0x10, floats(&[low[0], low[1], 0.0, low[0] + 16.0, low[1] + 24.0, 255.0]));
        file.put(0x28, 34u32.to_le_bytes());
        // the second row starts with its second cell, and says where its first one would be
        file.extend(shorts(&[0, 2, 0, 0, 1, 1, 1, 0, 0, 2, 3, 0]));
        file.extend([255, 10, 20, 30, 40, 0, 5, 15, 25, 35]);
        file
    }

    fn pixels(png: &[u8]) -> Vec<u8> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.next_frame(&mut pixels).unwrap();
        pixels
    }

    #[test]
    fn heights_become_pictures() {
        let file = square([0.0, 0.0]);
        assert_eq!(pixels(&picture(&file).unwrap()), [30, 40, 0, 20, 255, 10]);
        let map = HeightMap::read(&file).unwrap();
        assert_eq!(map.lowest, [0.0, 5.0, 0.0, 15.0, 25.0, 35.0]);
        assert_eq!(pixels(&map.deep(Side::Lowest).unwrap())[..4], [25, 25, 35, 35]);
        assert_eq!(pixels(&map.land(Side::Highest).unwrap())[6..9], [58, 96, 132]);
        // where a row starts can also be given as it is
        let mut same = file.clone();
        same.put(HEAD + 12, shorts(&[2]));
        assert_eq!(HeightMap::read(&same).unwrap(), map);

        let mut broken = file.clone();
        broken.put(HEAD + 10, shorts(&[2]));
        assert!(HeightMap::read(&broken).is_err());
        broken = file.clone();
        broken.put(8, [0]);
        assert!(HeightMap::read(&broken).is_err() && HeightMap::read(b"PAMH").is_err() && HeightMap::read(b"else").is_err());
        for length in 0..file.len() { assert!(HeightMap::read(&file[..length]).is_err()); }
    }

    #[test]
    fn heights_at_places() {
        let map = HeightMap::read(&square([100.0, 200.0])).unwrap();
        assert_eq!(map.cell(), [8.0, 8.0]);
        assert_eq!([[101.0, 201.0], [115.0, 201.0], [101.0, 210.0], [99.0, 201.0], [116.0, 224.0]].map(|place| map.at(Side::Highest, place)), [Some(255.0), Some(10.0), None, None, Some(40.0)]);
        // in the middle of a cell its own height, between two half of each; what is not known does not count
        assert_eq!([[112.0, 220.0], [108.0, 220.0], [104.0, 212.0], [100.0, 224.0]].map(|place| map.between(Side::Highest, place)), [Some(40.0), Some(35.0), None, Some(30.0)]);
        assert_eq!(map.between(Side::Highest, [108.0, 212.0]), Some(20.0));
    }

    #[test]
    fn squares_become_one_map() {
        let maps = [[0.0, 0.0], [16.0, 24.0]].map(|low| HeightMap::read(&square(low)).unwrap());
        let all = HeightMap::joined(&maps).unwrap();
        assert_eq!((all.across, all.up, all.full(), all.high), (4, 6, 10, [32.0, 48.0, 255.0]));
        assert_eq!([[1.0, 1.0], [17.0, 25.0], [17.0, 1.0]].map(|place| all.at(Side::Highest, place)), [Some(255.0), Some(255.0), None]);
        let mut wide = maps[0].clone();
        wide.high[0] = 160.0;
        assert!(HeightMap::joined(&[maps[0].clone(), wide]).is_err() && HeightMap::joined(&[]).is_err());
    }

    /// The older form: what no row has is the sea.
    #[test]
    fn the_older_form() {
        let mut file = vec![0; HEAD];
        file.put(0, b"MHIU\x01");
        file.put(6, shorts(&[3]));
        file.put(8, 2u32.to_le_bytes());
        file.put(0xC, floats(&[0.0, 0.0, -100.0, 30.0, 20.0, 155.0]));
        file.put(0x24, 18u32.to_le_bytes());
        file.put(0x28, [100]);
        file.extend(shorts(&[0, 0, 0, 0, 2, 1, -2, -1]));
        file.extend([200, 0]);
        let map = HeightMap::read(&file).unwrap();
        assert_eq!((&map.highest[..], map.full()), (&[0.0, 0.0, 0.0, 0.0, 0.0, 100.0][..], 1));
        let best = best(vec![HeightMap::read(&square([0.0, 0.0])).unwrap(), map]).unwrap();
        assert_eq!(best.iter().map(|one| one.0).collect::<Vec<_>>(), ["world", "older"]);
    }
}
