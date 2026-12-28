//! Writes the values of vertices in the form that the game's file has them in. Values that are still the same are left
//! alone: a program that read and wrote them may have changed their last digits.

use nyxara_core::error::{bail, ensure, Result};
use nyxara_formats::model::vertices::{bounds, normal_word, pack, put, split, Vertices, EIGHT_BYTES, NORMAL, PICTURE, PICTURE_STEP, POSITION, THREE_FLOATS, TWO_SHORTS};

/// By how much of the shape's size a position may be off after it went through another program: 0.01 mm in 4 m.
const ROUNDING: f32 = 3e-6;
/// The cosine of the angle, about one degree, that a normal may be off.
const SAME_WAY: f32 = 0.99985;

/// Tells whether a vertex was moved.
pub fn positions(out: &mut [u8], vertices: &Vertices, old: &[[f32; 3]], new: &[[f32; 3]]) -> Result<bool> {
    let [low, high] = bounds(old);
    let rounding = ROUNDING * (0..3).map(|axis| high[axis] - low[axis]).fold(0.0, f32::max);
    let start = vertices.column(POSITION)?;
    match vertices.form(POSITION) {
        THREE_FLOATS => {
            let moved = (0..new.len()).filter(|vertex| (0..3).any(|axis| (new[*vertex][axis] - old[*vertex][axis]).abs() > rounding));
            let mut any = false;
            for vertex in moved {
                put(out, start + 12 * vertex, &new[vertex]);
                any = true;
            }
            Ok(any)
        }
        EIGHT_BYTES => {
            let room = vertices.room(POSITION)?;
            ensure!(room >= new.len(), "the triangles have {} vertices and the game's file only {room}", new.len());
            let raw: Vec<[u32; 3]> = vertices.values(POSITION, room)?.into_iter().map(split).collect();
            let before = vertices.grid()?;
            // where a vertex was moved to along one axis; None if it was not
            let moved = |vertex: usize, place: usize| {
                let axis = before.axes[place];
                let (new, old) = (new.get(vertex)?[axis], old[vertex][axis]);
                ((new - old).abs() > 0.5 * before.step[place].abs() + rounding).then_some(new)
            };
            let value = |vertex: usize, place: usize| moved(vertex, place).unwrap_or_else(|| before.value(place, raw[vertex][place]));

            // where one leaves the box, the box has to grow, and then every number in it is another
            let mut grid = before;
            let mut fitted = [false; 3];
            for place in 0..3 {
                fitted[place] = (0..new.len()).filter_map(|vertex| moved(vertex, place)).any(|value| !before.number(place, value).1);
                if fitted[place] {
                    let (low, high) = (0..room).map(|vertex| value(vertex, place)).fold((f32::MAX, f32::MIN), |(low, high), value| (low.min(value), high.max(value)));
                    grid.fit(place, low, high);
                }
            }
            let mut any = false;
            for (vertex, old) in raw.iter().enumerate() {
                let numbers = std::array::from_fn(|place| {
                    let changed = fitted[place] || moved(vertex, place).is_some();
                    if changed { grid.number(place, value(vertex, place)).0 } else { old[place] }
                });
                if numbers != *old {
                    out[start + 8 * vertex..][..8].copy_from_slice(&pack(numbers));
                    any = true;
                }
            }
            if grid != before {
                grid.write(out, vertices.data);
                any = true;
            }
            Ok(any)
        }
        (size, format) => bail!("positions with {size} bytes in format 0x{format:02X} are unknown"),
    }
}

pub fn normals(out: &mut [u8], vertices: &Vertices, old: &[[f32; 3]], new: &[[f32; 3]]) -> Result<()> {
    let start = vertices.column(NORMAL)?;
    let form = vertices.form(NORMAL);
    for (vertex, (new, old)) in new.iter().zip(old).enumerate() {
        let same: f32 = new.iter().zip(old).map(|(a, b)| a * b).sum();
        // one without a length faces nowhere
        if same > SAME_WAY || *new == [0.0; 3] {
            continue;
        }
        if form == THREE_FLOATS {
            put(out, start + 12 * vertex, new);
            continue;
        }
        let place = &mut out[start + 4 * vertex..][..4];
        let word = u32::from_le_bytes(std::array::from_fn(|byte| place[byte]));
        let Some(word) = normal_word(form, word, *new) else { bail!("normals with {} bytes in format 0x{:02X} are unknown", form.0, form.1) };
        place.copy_from_slice(&word.to_le_bytes());
    }
    Ok(())
}

pub fn uvs(out: &mut [u8], vertices: &Vertices, old: &[[f32; 2]], new: &[[f32; 2]]) -> Result<()> {
    let start = vertices.column(PICTURE)?;
    let form = vertices.form(PICTURE);
    let near = if form == TWO_SHORTS { PICTURE_STEP / 2.0 } else { 0.0 } + 1e-6;
    let changed = new.iter().zip(old).enumerate().filter(|(_, (new, old))| new.iter().zip(*old).any(|(a, b)| (a - b).abs() > near));
    for (vertex, (new, _)) in changed {
        match form {
            EIGHT_BYTES => put(out, start + 8 * vertex, new),
            TWO_SHORTS => {
                let numbers = new.map(|number| (number / PICTURE_STEP).round());
                let range = f32::from(i16::MIN)..=f32::from(i16::MAX);
                ensure!(numbers.iter().all(|number| range.contains(number)), "a vertex is at {new:?} in its picture, and the game's file only has room for -4 to 4 here");
                out[start + 4 * vertex..][..4].copy_from_slice(&numbers.map(|number| (number as i16).to_le_bytes()).concat());
            }
            (size, format) => bail!("places in pictures with {size} bytes in format 0x{format:02X} are unknown"),
        }
    }
    Ok(())
}
