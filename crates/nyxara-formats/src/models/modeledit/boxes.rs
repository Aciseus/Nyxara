//! The game draws only what it can see, and it goes by the size that is given for each shape: spheres for meshlets, boxes for
//! geometries and models, both for drawables. These have to grow with what was moved.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{half, to_half, Resource};
use nyxara_formats::model::meshlets::Meshlets;
use nyxara_formats::model::search::{models, Found, LEVELS};
use nyxara_formats::model::vertices::{both, put, Bounds};
use std::collections::HashMap;

/// The new boxes of the geometries that were changed, by where their model is and by their number in it.
pub type Changed = HashMap<usize, HashMap<usize, Bounds>>;

/// The end of a meshlet's record that has nothing for the culling: then its radius does not count either.
const NOTHING: [u8; 8] = [0xFF, 0xF7, 0x7F, 0x00, 0xFF, 0x07, 0x00, 0x00];

/// Lets each meshlet's radius grow by the longest way that one of its vertices was moved.
pub fn widen(out: &mut [u8], file: &Resource, buffer: usize, old: &[[f32; 3]], new: &[[f32; 3]]) -> Result<()> {
    let meshlets = Meshlets::read(file, buffer)?;
    for meshlet in &meshlets.all {
        let vertices = meshlets.vertices(meshlet).iter().map(|vertex| *vertex as usize);
        let way = |vertex: usize| Some(old.get(vertex)?.iter().zip(new.get(vertex)?).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt());
        let longest = vertices.filter_map(way).fold(0.0, f32::max);
        if longest <= 1e-6 || file.get::<[u8; 8]>(meshlet.at + 8)? == NOTHING {
            continue;
        }
        let radius = half(file.get(meshlet.at + 2)?) + longest;
        // rounded up
        let bits = to_half(radius);
        let bits = if half(bits) < radius { bits + 1 } else { bits };
        ensure!(half(bits).is_finite(), "a vertex was moved too far");
        out[meshlet.at + 2..][..2].copy_from_slice(&bits.to_le_bytes());
    }
    Ok(())
}

/// A box in a file: two corners with a fourth number each, which mostly is the corner's x again.
#[derive(Clone, Copy)]
struct Written([[f32; 4]; 2]);

impl Written {
    const SIZE: usize = 32;

    fn read(file: &Resource, at: usize) -> Result<Written> {
        file.get(at).map(Written)
    }

    fn bounds(self) -> Bounds {
        self.0.map(|[x, y, z, _]| [x, y, z])
    }

    fn with(self, bounds: Bounds) -> Written {
        Written(std::array::from_fn(|corner| {
            let [old, .., more] = self.0[corner];
            let [x, y, z] = bounds[corner];
            [x, y, z, if more == old { x } else { more }]
        }))
    }

    fn write(self, out: &mut [u8], at: usize) {
        put(out, at, self.0.as_flattened());
    }
}

fn around(boxes: impl Iterator<Item = Bounds>) -> Option<Bounds> {
    boxes.reduce(both)
}

/// Writes the boxes of what was changed, and those of the models and drawables that it is in.
pub fn update(out: &mut [u8], file: &Resource, found: &[Found], changed: &Changed) -> Result<()> {
    if changed.is_empty() {
        return Ok(());
    }
    // where the boxes of a model are: its own first, then one for each geometry if there are several
    let place = |model: usize| file.near(model + 0x18);
    for model in found.iter().flat_map(|found| &found.models) {
        let (Some(new), Some(at)) = (changed.get(&model.at), place(model.at)) else { continue };
        let own = Written::read(file, at)?;
        let count = model.geometries.len();
        if count == 1 {
            let new = new.values().next().context("a changed model without a changed shape")?;
            own.with(*new).write(out, at);
            continue;
        }
        let mut old_boxes = Vec::with_capacity(count);
        let mut new_boxes = Vec::with_capacity(count);
        for number in 0..count {
            let at = at + Written::SIZE * (1 + number);
            let old = Written::read(file, at)?;
            old_boxes.push(old.bounds());
            new_boxes.push(new.get(&number).copied().unwrap_or(old.bounds()));
            if let Some(new) = new.get(&number) {
                old.with(*new).write(out, at);
            }
        }
        let (old, new) = (around(old_boxes.into_iter()), around(new_boxes.into_iter()).context("a model without shapes")?);
        // if it was not just the box around its shapes, there is a reason for that, and it only grows
        let new = if old == Some(own.bounds()) { new } else { both(own.bounds(), new) };
        own.with(new).write(out, at);
    }

    for found in found {
        let all: Vec<usize> = LEVELS.iter().filter_map(|level| models(file, found.at, *level)).flatten().map(|model| model.at).collect();
        if !all.iter().any(|model| changed.contains_key(model)) {
            continue;
        }
        let places: Vec<usize> = all.into_iter().filter_map(place).collect();
        let boxes = |file: &Resource| -> Result<Option<Bounds>> { Ok(around(places.iter().map(|at| Ok(Written::read(file, *at)?.bounds())).collect::<Result<Vec<_>>>()?.into_iter())) };
        let (Some(old), Some(new)) = (boxes(file)?, boxes(&Resource::new(out, file.first))?) else { continue };
        // some have none, and tiles of the map have one that counts from the middle of the map
        let [low, high] = Written::read(file, found.at + 0x30)?.bounds();
        let holds = (0..3).all(|axis| low[axis] <= old[0][axis] + 1e-3 && high[axis] >= old[1][axis] - 1e-3);
        if !holds {
            continue;
        }
        let [low, high] = new;
        let middle: [f32; 3] = std::array::from_fn(|axis| (low[axis] + high[axis]) / 2.0);
        let across = (0..3).map(|axis| (high[axis] - low[axis]).powi(2)).sum::<f32>().sqrt();
        put(out, found.at + 0x20, &middle);
        put(out, found.at + 0x2C, &[across / 2.0]);
        put(out, found.at + 0x30, &low);
        put(out, found.at + 0x40, &high);
    }
    Ok(())
}
