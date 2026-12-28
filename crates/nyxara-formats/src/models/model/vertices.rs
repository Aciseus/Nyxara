//! The vertices of a geometry. Their buffer has a table with 52 columns, most of them empty: for each, where in the data it
//! starts, how many bytes a vertex has there, and the number of the format. A column holds one kind of value for all
//! vertices, one after another.

use nyxara_core::error::{bail, Context, Result};
use nyxara_core::resource::{Resource, Value};
use nyxara_formats::models::model::meshlets::length;

pub const POSITION: usize = 0;
pub const NORMAL: usize = 4;
const WEIGHTS: [usize; 2] = [16, 17];
const BONES: [usize; 2] = [20, 21];
const COLOUR: usize = 24;
const REGION: usize = 26;
/// Where a vertex is in a picture. The next three columns are the same for other pictures.
pub const PICTURE: usize = 28;
const COLUMNS: usize = 52;
/// Where in the table the sizes and the formats are.
const SIZES: usize = 4 * COLUMNS;
const FORMATS: usize = SIZES + COLUMNS;
const TABLE: usize = FORMATS + COLUMNS;

/// How many bytes a vertex has in a column, and the number of their format.
pub type Form = (u8, u8);
pub const THREE_FLOATS: Form = (12, 0x06);
/// Two numbers of 24 and one of 16 bits for a position, see `Grid`. For a place in a picture it is two floats.
pub const EIGHT_BYTES: Form = (8, 0x10);
/// Two numbers of 16 bits with 8192 to the width of a picture.
pub const TWO_SHORTS: Form = (4, 0x26);
/// A direction as a place in a square, see `fold`.
pub const SQUARE: Form = (4, 0x29);
/// Three numbers of 10 bits.
pub const THREE_TENS: Form = (4, 0x18);
const FOUR_BYTES: Form = (4, 0x1C);

/// The step of a `TWO_SHORTS`.
pub const PICTURE_STEP: f32 = 1.0 / 8192.0;

#[derive(Clone, Copy)]
pub struct Vertices<'a> {
    file: Resource<'a>,
    buffer: usize,
    table: usize,
    /// Where the data starts.
    pub data: usize,
}

impl<'a> Vertices<'a> {
    pub fn read(file: &Resource<'a>, buffer: usize) -> Result<Vertices<'a>> {
        let data = file.far(buffer + 0x18).context("the vertices are missing")?;
        let table = file.near(buffer + 0x40).filter(|table| table + TABLE <= file.first).context("there is no table of what the vertices have")?;
        Ok(Vertices { file: *file, buffer, table, data })
    }

    pub fn form(&self, column: usize) -> Form {
        (self.file.bytes[self.table + SIZES + column], self.file.bytes[self.table + FORMATS + column])
    }

    fn start(&self, column: usize) -> Result<usize> {
        Ok(self.file.get::<u32>(self.table + 4 * column)? as usize)
    }

    /// Where in the file a column is.
    pub fn column(&self, column: usize) -> Result<usize> {
        Ok(self.data + self.start(column)?)
    }

    /// The first `count` values of a column.
    pub fn values<T: Value>(&self, column: usize, count: usize) -> Result<Vec<T>> {
        self.file.list(self.column(column)?, count)
    }

    /// How many vertices a column has, up to the next one or the end of the data.
    pub fn room(&self, column: usize) -> Result<usize> {
        let start = self.start(column)?;
        let mut end = length(&self.file, self.buffer)?;
        for other in (0..COLUMNS).filter(|other| self.form(*other).0 != 0) {
            let next = self.start(other)?;
            if next > start {
                end = end.min(next);
            }
        }
        Ok(end.saturating_sub(start) / usize::from(self.form(column).0).max(1))
    }

    pub fn grid(&self) -> Result<Grid> {
        Grid::read(&self.file, self.data)
    }

    pub fn positions(&self, count: usize) -> Result<Vec<[f32; 3]>> {
        match self.form(POSITION) {
            THREE_FLOATS => self.values(POSITION, count),
            EIGHT_BYTES => {
                let grid = self.grid()?;
                Ok(self.values(POSITION, count)?.into_iter().map(|bytes| grid.position(split(bytes))).collect())
            }
            (size, format) => bail!("positions with {size} bytes in format 0x{format:02X} are unknown"),
        }
    }

    /// None at all if the vertices have no normals.
    pub fn normals(&self, count: usize) -> Result<Vec<[f32; 3]>> {
        let raw: Vec<[f32; 3]> = match self.form(NORMAL) {
            (0, _) => return Ok(Vec::new()),
            THREE_FLOATS => self.values(NORMAL, count)?,
            SQUARE => self.values(NORMAL, count)?.into_iter().map(|word| unfold(numbers(word, square_bits(word)))).collect(),
            THREE_TENS => self.values(NORMAL, count)?.into_iter().map(|word| numbers(word, 10)).collect(),
            (size, format) => bail!("normals with {size} bytes in format 0x{format:02X} are unknown"),
        };
        Ok(raw.into_iter().map(|normal| unit(normal).unwrap_or([0.0, 0.0, 1.0])).collect())
    }

    /// Where the vertices are in the pictures of one of four sets.
    pub fn uvs(&self, set: usize, count: usize) -> Result<Option<Vec<[f32; 2]>>> {
        let column = PICTURE + set;
        Ok(match self.form(column) {
            TWO_SHORTS => Some(self.values::<[i16; 2]>(column, count)?.into_iter().map(|uv| uv.map(|number| f32::from(number) * PICTURE_STEP)).collect()),
            EIGHT_BYTES => Some(self.values(column, count)?),
            _ => None,
        })
    }

    pub fn colours(&self, count: usize) -> Result<Vec<[u8; 4]>> {
        if self.form(COLOUR) == FOUR_BYTES { self.values(COLOUR, count) } else { Ok(Vec::new()) }
    }

    /// On what people wear and on their skin: the region of each vertex, by which clothes say what is not seen under them, and
    /// another by which a part hides some of itself. Nothing if all are 0.
    pub fn regions(&self, count: usize) -> Result<Vec<[u8; 2]>> {
        if self.form(REGION) != FOUR_BYTES {
            return Ok(Vec::new());
        }
        let all: Vec<[u8; 2]> = self.values::<[u8; 4]>(REGION, count)?.iter().map(|four| [four[0], four[1]]).collect();
        Ok(if all.iter().all(|region| *region == [0, 0]) { Vec::new() } else { all })
    }

    /// Up to eight bones for each vertex, as the model counts them, and how much of 255 it follows each. A bone it does
    /// not follow is 0. None at all if the shape does not bend.
    pub fn skin(&self, count: usize) -> Result<(Vec<[u16; 8]>, Vec<[u8; 8]>)> {
        if self.form(BONES[0]).0 == 0 {
            return Ok(Default::default());
        }
        let mut joints = vec![[0; 8]; count];
        let mut weights = vec![[0; 8]; count];
        for (half, (bones, amounts)) in BONES.into_iter().zip(WEIGHTS).enumerate() {
            let Some((most, bones)) = self.bones(bones, count)? else { continue };
            let amounts = match self.form(amounts) {
                // no weights: the first bone alone
                (0, _) => vec![[255, 0, 0, 0]; count],
                FOUR_BYTES => self.values(amounts, count)?,
                (size, format) => bail!("weights with {size} bytes in format 0x{format:02X} are unknown"),
            };
            for (vertex, (bones, amounts)) in bones.iter().zip(&amounts).enumerate() {
                for place in (0..most).filter(|place| amounts[*place] != 0) {
                    joints[vertex][4 * half + place] = bones[place];
                    weights[vertex][4 * half + place] = amounts[place];
                }
            }
        }
        Ok((joints, weights))
    }

    /// The bones in a column, and how many a vertex has there.
    fn bones(&self, column: usize, count: usize) -> Result<Option<(usize, Vec<[u16; 4]>)>> {
        fn each<T: Value>(vertices: &Vertices, column: usize, count: usize, four: impl Fn(T) -> [u16; 4]) -> Result<Vec<[u16; 4]>> {
            Ok(vertices.values(column, count)?.into_iter().map(four).collect())
        }
        Ok(Some(match self.form(column) {
            (0, _) => return Ok(None),
            (1, 0x3E) => (1, each(self, column, count, |bone: u8| [bone.into(), 0, 0, 0])?),
            (2, 0x39) => (1, each(self, column, count, |bone| [bone, 0, 0, 0])?),
            (4, 0x1E) => (4, each(self, column, count, |bones: [u8; 4]| bones.map(u16::from))?),
            (8, 0x0C) => (4, self.values(column, count)?),
            // the upper 20 bits are something else
            (16, 0x03) => (4, each(self, column, count, |bones: [u32; 4]| bones.map(|bone| bone as u16 & 0xFFF))?),
            (size, format) => bail!("bone numbers with {size} bytes in format 0x{format:02X} are unknown"),
        }))
    }
}

/// What packed positions are counted in: steps from the lowest corner of a box. This is in the first bytes of the data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Of each of the three numbers in a position.
    pub start: [f32; 3],
    pub step: [f32; 3],
    /// Which of x, y and z each number is, as 0, 1 and 2.
    pub axes: [usize; 3],
}

/// Where in the data the grid's starts and its steps are. The number of the order follows the starts.
const STARTS: usize = 0x60;
const ORDER: usize = 0x6C;
const STEPS: usize = 0x70;
/// The most that each of the three numbers can be.
pub const MOST: [u32; 3] = [0xFF_FFFF, 0xFF_FFFF, 0xFFFF];

impl Grid {
    fn read(file: &Resource, data: usize) -> Result<Grid> {
        // the short number is for the axis that the shape is flattest along
        let axes = match file.get::<u32>(data + ORDER)? {
            0 => [2, 1, 0],
            1 => [2, 0, 1],
            2 => [0, 1, 2],
            order => bail!("the order {order} of a position's numbers is unknown"),
        };
        Ok(Grid { start: file.get(data + STARTS)?, step: file.get(data + STEPS)?, axes })
    }

    pub fn write(&self, bytes: &mut [u8], data: usize) {
        for (at, numbers) in [(STARTS, self.start), (STEPS, self.step)] {
            put(bytes, data + at, &numbers);
        }
    }

    /// What a number of a position is in metres.
    pub fn value(&self, place: usize, number: u32) -> f32 {
        number as f32 * self.step[place] + self.start[place]
    }

    pub fn position(&self, numbers: [u32; 3]) -> [f32; 3] {
        let mut position = [0.0; 3];
        for (place, number) in numbers.into_iter().enumerate() {
            position[self.axes[place]] = self.value(place, number);
        }
        position
    }

    /// The number nearest to a value, and whether the value is in the box at all.
    pub fn number(&self, place: usize, value: f32) -> (u32, bool) {
        let number = ((f64::from(value) - f64::from(self.start[place])) / f64::from(self.step[place])).round();
        let most = f64::from(MOST[place]);
        (number.clamp(0.0, most) as u32, (0.0..=most).contains(&number))
    }

    /// Makes the box just large enough for values from `low` to `high`.
    pub fn fit(&mut self, place: usize, low: f32, high: f32) {
        let step = ((f64::from(high) - f64::from(low)) / f64::from(MOST[place])) as f32;
        self.start[place] = low;
        // where all values are the same, any step will do
        self.step[place] = if step > 0.0 { step } else { self.step[place].max(1e-6) };
    }
}

/// The three numbers of a packed position. The lowest byte of the second one comes first of all.
pub fn split([low, a, b, c, d, e, f, g]: [u8; 8]) -> [u32; 3] {
    [[a, b, c, 0], [low, d, e, 0], [f, g, 0, 0]].map(u32::from_le_bytes)
}

pub fn pack(numbers: [u32; 3]) -> [u8; 8] {
    let [[a, b, c, _], [low, d, e, _], [f, g, ..]] = numbers.map(u32::to_le_bytes);
    [low, a, b, c, d, e, f, g]
}

/// The same direction with length 1; None for a vector without a length.
pub fn unit(vector: [f32; 3]) -> Option<[f32; 3]> {
    let length = vector.iter().map(|number| number * number).sum::<f32>().sqrt();
    (length > 0.0).then(|| vector.map(|number| number / length))
}

/// The first three numbers of `bits` bits in `word`, the full range being -1 to 1.
fn numbers(word: u32, bits: u32) -> [f32; 3] {
    let most = (1u32 << bits) - 1;
    [0, bits, 2 * bits].map(|at| (word >> at & most) as f32 / most as f32 * 2.0 - 1.0)
}

/// How long the two numbers of a `SQUARE` are: its highest bit tells.
fn square_bits(word: u32) -> u32 {
    if word >> 31 == 1 { 10 } else { 8 }
}

/// Lays the directions out flat: take the octahedron with its corners at 1 on each axis, press its upper half flat, and
/// fold the four sides of the lower half outwards. This fills a square from -1 to 1.
pub fn fold(normal: [f32; 3]) -> [f32; 2] {
    let size = normal.iter().map(|number| number.abs()).sum::<f32>();
    if size == 0.0 {
        return [0.0; 2];
    }
    let [x, y] = [normal[0] / size, normal[1] / size];
    if normal[2] >= 0.0 {
        return [x, y];
    }
    let side = |number: f32| if number < 0.0 { -1.0 } else { 1.0 };
    [(1.0 - y.abs()) * side(x), (1.0 - x.abs()) * side(y)]
}

/// The way back, not yet with length 1.
fn unfold([x, y, _]: [f32; 3]) -> [f32; 3] {
    let up = 1.0 - x.abs() - y.abs();
    let below = (-up).max(0.0);
    [x - below.copysign(x), y - below.copysign(y), up]
}

/// `old` with another normal, in one of the two forms that are one word; the bits that are not part of it stay.
pub fn normal_word(form: Form, old: u32, normal: [f32; 3]) -> Option<u32> {
    let (values, bits) = match form {
        SQUARE => (fold(normal).to_vec(), square_bits(old)),
        THREE_TENS => (normal.to_vec(), 10),
        _ => return None,
    };
    let most = (1u32 << bits) - 1;
    let set = |word: u32, (place, value): (usize, &f32)| {
        let at = bits * place as u32;
        let number = ((value.clamp(-1.0, 1.0) + 1.0) / 2.0 * most as f32).round() as u32;
        word & !(most << at) | number << at
    };
    Some(values.iter().enumerate().fold(old, set))
}

pub fn put(bytes: &mut [u8], at: usize, numbers: &[f32]) {
    for (place, number) in bytes[at..at + 4 * numbers.len()].chunks_exact_mut(4).zip(numbers) {
        place.copy_from_slice(&number.to_le_bytes());
    }
}

/// The lowest and the highest corner of a box.
pub type Bounds = [[f32; 3]; 2];

/// The box around some points.
pub fn bounds(points: &[[f32; 3]]) -> Bounds {
    points.iter().fold([[f32::MAX; 3], [f32::MIN; 3]], |around, point| both(around, [*point; 2]))
}

/// The box around two boxes.
pub fn both([low, high]: Bounds, other: Bounds) -> Bounds {
    [std::array::from_fn(|axis| low[axis].min(other[0][axis])), std::array::from_fn(|axis| high[axis].max(other[1][axis]))]
}
