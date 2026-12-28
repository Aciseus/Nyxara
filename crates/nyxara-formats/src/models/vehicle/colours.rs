//! The colours of a vehicle's parts. Body, seats, trims and engine share a few shaders with two layers, and none of these has a
//! picture of its colours: each vertex has the number of its part, from 0 to 255, in the alpha of its colour. A vehicle's
//! `vehicleinfostr` says for each number which colour and which surface it comes with, and the vehicle's recipe changes some.
//!
//! A colour of the shared data is a colour or, if that is black, a row of the palette: a texture that all vehicles have, with
//! eight pictures of 256 rows. Where in the row a point of the model is, the green of the first layer's map says. A surface
//! says between which two numbers it is how much of a metal and how rough; the layer's other map has where between them.
//!
//! Some of these shaders have holes or can be seen through: grilles, the windows of helicopters, lettering. How much is there of
//! them is in the alpha of the first layer's map.
//!
//! In a recipe, a feature gives a group of parts a channel, and another one gives the channel a colour and a surface.

use nyxara_formats::model::{self, drawn, Drawable, Finish, Geometry};
use nyxara_formats::models::vehicle::recipe::{Data, Record};
use nyxara_formats::picture;
use nyxara_formats::stores::Stores;
use rayon::prelude::*;
use std::collections::HashMap;

mod class {
    /// The colours and surfaces of a vehicle's parts, and a list of each.
    pub const PARTS: u32 = 0xF142_44FD;
    pub const COLOUR: u32 = 0xF137_9639;
    pub const SURFACE: u32 = 0x9E4D_E959;
    /// What a surface is made of.
    pub const MATTER: u32 = 0x307F_162C;
    /// Which set of parts a vehicle has.
    pub const SHAPE: u32 = 0xFC1C_7000;
    /// A group of parts that all vehicles have, and one that a feature of the recipe makes.
    pub const GROUP: u32 = 0x0006_39E9;
    pub const OWN_GROUP: u32 = 0x6225_734F;
    /// Gives a group a channel, and a channel its look.
    pub const BIND: u32 = 0x501F_F112;
    pub const LOOK: u32 = 0xB943_08F5;
    /// Features to choose one from, and one that stands for something else.
    pub const CHOICE: u32 = 0xF5E9_D7DF;
    pub const OTHER: u32 = 0x51AA_B7C1;
    pub const PART: u32 = 0x0CAE_F606;
}

pub const CLASSES: [u32; 11] = [
    class::PARTS, class::COLOUR, class::SURFACE, class::MATTER, class::SHAPE, class::GROUP, class::OWN_GROUP, class::BIND, class::LOOK, class::CHOICE,
    class::OTHER,
];

mod member {
    // of a set of parts: its name in 64 bits, and two lists of lists
    pub const NAME: u32 = 0xE6E1_7F14;
    pub const COLOURS: [u32; 3] = [0x7847_6477, 0x2EFF_F0AE, 0x4F9F_7603];
    pub const SURFACES: [u32; 3] = [0x9AC2_B332, 0x4E3E_21E7, 0x8576_D517];
    pub const VEHICLE: u32 = 0xFB1F_80FF;
    pub const SHAPE: u32 = 0x9629_979A;

    // of a colour: "colour", a row of the palette and in which of its pictures
    pub const COLOUR: u32 = 0x5BDC_13E3;
    pub const ROW: u32 = 0xC831_3558;
    pub const PAGE: u32 = 0xADB5_2EC3;
    // of a surface and of its matter: the lowest and the highest
    pub const MATTER: u32 = 0x2CC7_2F7C;
    pub const METAL: [u32; 2] = [0xF763_652D, 0x09DD_33C1];
    pub const ROUGH: [u32; 2] = [0xE4BE_3B70, 0x26E5_D460];

    pub const IDS: u32 = 0x3ACB_CE85;
    pub const GROUP: u32 = 0x662D_9B79;
    pub const OWN_IDS: u32 = 0xE9BF_9F2D;
    // of a binding: "Priority", and whether it is for the colour and for the surface
    pub const CHANNEL: u32 = 0x178C_C382;
    pub const PRIORITY: u32 = 0x1470_EDC0;
    pub const FOR_COLOUR: u32 = 0xC8D2_7281;
    /// Of a channel's look this is the surface.
    pub const SURFACE: u32 = 0x7A84_E7BF;
    pub const OF_CHANNEL: u32 = 0xCA20_65A9;
    pub const NEW_COLOUR: u32 = 0x2C89_A8D2;
    // of a part, of a choice, of what stands for another feature
    pub const FEATURES: u32 = 0x61E1_E572;
    pub const CHOICES: u32 = 0xBF34_0AAB;
    pub const OTHER: u32 = 0x5EB5_E655;
    /// "type"
    pub const SORT: u32 = 0x3165_B05D;
}

/// The channel of the body and the colour of its paint. Which paint it is, the recipe says elsewhere.
const BODY: u32 = 0x7ED7_6B9F;
const PAINT: u32 = 0x2640_0A11;
/// Ten features give tyres a colour, which paints them all over: no tyre in the game looks like that.
const TYRES: u32 = 0x976F_E07E;
/// What a feature stands for: this is a part whose features count too.
const A_PART: u8 = 5;

/// What the shaders with two layers have: the palette, and the maps of the first layer.
pub const PALETTE: u32 = 0x19DF_25D7;
const PLACES: u32 = 0x3463_94EA;
const MATTER: u32 = 0x2BB2_EDE8;
/// Lettering and the like can have a picture of its colours.
const PICTURE: u32 = 0xC8E8_C282;
/// The palette of all vehicles, for a shader that names none.
const COLUMNS: usize = 128;
const ROWS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Colour {
    /// As on a screen.
    Plain([u8; 3]),
    /// As light: the paints of the recipes are given like this.
    Light([u8; 3]),
    Row { page: u8, row: u8 },
}

/// How a part looks. The numbers go from 0 to 255 so that looks can be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub colour: Colour,
    pub metal: [u8; 2],
    pub rough: [u8; 2],
}

const UNKNOWN: Look = Look { colour: Colour::Plain([96; 3]), metal: [0; 2], rough: [128; 2] };

/// The looks of all parts of a vehicle.
pub type Looks = Vec<Look>;

/// The data that a vehicle's colours are in: its own, that of its parts, and what all vehicles share.
pub struct Sources<'l, 'a> {
    pub own: &'l Data<'a>,
    pub parts: &'l Data<'a>,
    pub shared: &'l [&'l Data<'static>],
}

impl<'l, 'a: 'l> Sources<'l, 'a> {
    fn find(&self, class: u32, name: u32) -> Option<Record<'l, 'a>> {
        self.own.of(class, name).or_else(|| self.shared.iter().find_map(|data| data.of(class, name)))
    }

    fn colour(&self, name: u32) -> Option<Colour> {
        let record = self.find(class::COLOUR, name)?;
        let [red, green, blue, _] = record.get::<[u8; 4]>(member::COLOUR)?;
        let (row, page) = (record.get::<i16>(member::ROW).unwrap_or(-1), record.get::<i8>(member::PAGE).unwrap_or(-1));
        match (u8::try_from(row), u8::try_from(page)) {
            (Ok(row), Ok(page)) if [red, green, blue] == [0; 3] => Some(Colour::Row { page, row }),
            _ => Some(Colour::Plain([red, green, blue])),
        }
    }

    fn surface(&self, name: u32) -> Option<[[u8; 2]; 2]> {
        let matter = self.find(class::MATTER, self.find(class::SURFACE, name)?.get(member::MATTER)?)?;
        Some([member::METAL, member::ROUGH].map(|ends| ends.map(|end| (matter.get::<f32>(end).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8)))
    }

    /// The features of a recipe's parts, one after the other. Of those to choose from, the first is taken.
    fn features(&self, parts: impl Iterator<Item = u32>) -> Vec<u32> {
        let of = |part: u32| -> Vec<u32> { self.find(class::PART, part).map(|part| part.names(member::FEATURES).collect()).unwrap_or_default() };
        let mut out = Vec::new();
        // a feature that leads to another part, and that one to the next, up to three times
        let mut open: Vec<(u32, u8)> = Vec::new();
        for part in parts {
            open.extend(of(part).into_iter().rev().map(|feature| (feature, 0)));
            while let Some((feature, depth)) = open.pop() {
                out.push(feature);
                if depth == 3 {
                    continue;
                }
                let other = self.find(class::OTHER, feature).filter(|other| other.get::<u8>(member::SORT) == Some(A_PART)).and_then(|other| other.get(member::OTHER));
                let choice = self.find(class::CHOICE, feature).and_then(|choice| choice.names(member::CHOICES).next());
                for part in [other, choice].into_iter().flatten() {
                    open.extend(of(part).into_iter().rev().map(|feature| (feature, depth + 1)));
                }
            }
        }
        out
    }

    /// The looks of the parts of `vehicle` as its first recipe has them.
    pub fn looks(&self, vehicle: u32) -> Option<Looks> {
        let shape = self.own.all(class::SHAPE).find(|shape| shape.get(member::VEHICLE) == Some(vehicle)).and_then(|shape| shape.get::<u64>(member::SHAPE));
        let sets: Vec<Record> = self.parts.all(class::PARTS).collect();
        let set = sets.iter().find(|set| shape.is_some() && set.get(member::NAME) == shape).or(sets.first())?;
        let names = |[outer, inner, name]: [u32; 3]| -> Vec<u32> {
            set.list(outer).first().map(|list| list.list(inner).iter().map(|part| part.get(name).unwrap_or(0)).collect()).unwrap_or_default()
        };
        let (mut colours, mut surfaces) = (names(member::COLOURS), names(member::SURFACES));
        if colours.len() != 256 || surfaces.len() != 256 {
            return None;
        }
        self.change(vehicle, &mut colours, &mut surfaces);

        let paint = self.own.paint(vehicle).map(|[red, green, blue, _]| Colour::Light([red, green, blue]));
        let (mut known, mut matter): (HashMap<u32, Colour>, HashMap<u32, [[u8; 2]; 2]>) = Default::default();
        Some(colours.into_iter().zip(surfaces).map(|(colour, surface)| {
            let [metal, rough] = *matter.entry(surface).or_insert_with(|| self.surface(surface).unwrap_or([UNKNOWN.metal, UNKNOWN.rough]));
            let colour = match paint.filter(|_| colour == PAINT) {
                Some(paint) => paint,
                None => *known.entry(colour).or_insert_with(|| self.colour(colour).unwrap_or(UNKNOWN.colour)),
            };
            Look { colour, metal, rough }
        }).collect())
    }

    /// Changes the colours and surfaces of the parts like the first recipe does.
    fn change(&self, vehicle: u32, colours: &mut [u32], surfaces: &mut [u32]) {
        let Some(recipe) = self.own.first(vehicle) else { return };
        let features = self.features(recipe.names(nyxara_formats::models::vehicle::recipe::PARTS));
        let of = |class: u32| features.iter().filter_map(move |feature| self.find(class, *feature));
        let groups: HashMap<u32, Vec<u8>> = of(class::OWN_GROUP).filter_map(|group| Some((group.get(member::GROUP)?, group.bytes(member::OWN_IDS)))).collect();
        // the last one that says something about a channel counts
        let channels: HashMap<u32, (u32, u32)> = of(class::LOOK).filter_map(|look| {
            Some((look.get(member::OF_CHANNEL)?, (look.get(member::NEW_COLOUR).unwrap_or(0), look.get(member::SURFACE).unwrap_or(0))))
        }).collect();
        let mut binds: Vec<Record> = of(class::BIND).collect();
        binds.sort_by_key(|bind| bind.get::<i32>(member::PRIORITY).unwrap_or(0));
        for bind in binds {
            let (Some(group), Some(channel)) = (bind.get::<u32>(member::GROUP), bind.get::<u32>(member::CHANNEL)) else { continue };
            let (colour, surface) = match channels.get(&channel) {
                _ if channel == TYRES => continue,
                Some(look) => *look,
                None if channel == BODY => (PAINT, 0),
                None => continue,
            };
            let shared;
            let ids = match groups.get(&group) {
                Some(ids) => ids,
                None => {
                    shared = self.find(class::GROUP, group).map(|group| group.bytes(member::IDS)).unwrap_or_default();
                    &shared
                }
            };
            let is_for = |what: u32| bind.get::<u8>(what) == Some(1);
            for id in ids {
                if colour != 0 && is_for(member::FOR_COLOUR) && self.find(class::COLOUR, colour).is_some() {
                    colours[*id as usize] = colour;
                }
                if surface != 0 && is_for(member::SURFACE) && self.find(class::SURFACE, surface).is_some() {
                    surfaces[*id as usize] = surface;
                }
            }
        }
    }
}

/// A colour of a screen as light.
fn light(number: u8) -> f32 {
    let number = f32::from(number) / 255.0;
    if number <= 0.04045 { number / 12.92 } else { ((number + 0.055) / 1.055).powf(2.4) }
}

/// Light as a screen counts it.
pub fn shown(light: u8) -> u8 {
    let light = f32::from(light) / 255.0;
    let number = if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
    (number * 255.0).round() as u8
}

/// The palette, picture by picture: red, green and blue of each column of each row.
struct Palette(Vec<Vec<u8>>);

impl Palette {
    fn read(stores: &Stores, hash: Option<u64>) -> Option<Palette> {
        let (width, height, slices) = stores.slices(hash?)?;
        ((width, height) == (COLUMNS, ROWS)).then_some(Palette(slices))
    }

    /// The colours along a row; grey if there is no such row.
    fn row(&self, page: u8, row: u8) -> Vec<[u8; 3]> {
        let start = 4 * COLUMNS * row as usize;
        let row = self.0.get(page as usize).and_then(|page| page.get(start..start + 4 * COLUMNS));
        row.map_or_else(|| vec![[128; 3]; COLUMNS], |row| row.chunks_exact(4).map(|colour| [colour[0], colour[1], colour[2]]).collect())
    }
}

/// Where in a row the points of a model are: one number for all of it, or a map. If one can see through the model, `clear` says how
/// much of it is there, from 0 to 1 or from 0 to 255.
enum Places {
    One { place: f32, clear: Option<f32> },
    Map { width: usize, height: usize, green: Vec<u8>, clear: Option<Vec<u8>> },
}

/// The largest side of the pictures made for looking at a vehicle, which has many of them.
const MOST: usize = 1024;

impl Places {
    fn mean(&self) -> f32 {
        match self {
            Places::One { place, .. } => *place,
            Places::Map { green, .. } => green.iter().map(|place| f64::from(*place)).sum::<f64>() as f32 / green.len().max(1) as f32 / 255.0,
        }
    }
}

/// The picture of a map if it is a map and no picture of colours.
fn pixels(stores: &Stores, hash: Option<u64>) -> Option<(usize, usize, Vec<u8>)> {
    let (width, height, bytes, colours) = stores.pixels(hash?)?;
    (!colours).then_some((width as usize, height as usize, bytes))
}

/// `clear` is whether the map's alpha counts.
fn places(map: Option<(usize, usize, Vec<u8>)>, clear: bool) -> Places {
    let Some((width, height, bytes)) = map else { return Places::One { place: 0.5, clear: None } };
    if width.min(height) < 8 {
        let number = |channel: usize| bytes.get(channel).map(|number| f32::from(*number) / 255.0);
        return Places::One { place: number(1).unwrap_or(0.5), clear: number(3).filter(|_| clear) };
    }
    let step = (width.max(height) / MOST).max(1);
    let (wide, high) = (width / step, height / step);
    // the mean of a square of `step` points
    let smaller = |channel: usize| -> Vec<u8> {
        (0..wide * high).map(|at| {
            let (x, y) = (at % wide * step, at / wide * step);
            let sum: u32 = (0..step * step).map(|point| u32::from(bytes[4 * ((y + point / step) * width + x + point % step) + channel])).sum();
            (sum / (step * step) as u32) as u8
        }).collect()
    };
    Places::Map { width: wide, height: high, green: smaller(1), clear: clear.then(|| smaller(3)) }
}

/// The mean of a map's red and green, from 0 to 1.
fn between(map: Option<(usize, usize, Vec<u8>)>) -> [f32; 2] {
    let Some((_, _, bytes)) = map.filter(|map| !map.2.is_empty()) else { return [0.5; 2] };
    let count = bytes.len() as f64 / 4.0;
    [0, 1].map(|channel| (bytes.iter().skip(channel).step_by(4).map(|number| f64::from(*number)).sum::<f64>() / count / 255.0) as f32)
}

impl Look {
    fn finish(&self, palette: &Palette, places: f32, matter: [f32; 2]) -> Finish {
        let colour = match self.colour {
            Colour::Plain(colour) => colour.map(light),
            Colour::Light(colour) => colour.map(|number| f32::from(number) / 255.0),
            Colour::Row { page, row } => palette.row(page, row)[(places.clamp(0.0, 1.0) * (COLUMNS - 1) as f32).round() as usize].map(light),
        };
        let at = |[low, high]: [u8; 2], place: f32| (f32::from(low) + (f32::from(high) - f32::from(low)) * place) / 255.0;
        Finish { colour: [colour[0], colour[1], colour[2], 1.0], metal: at(self.metal, matter[0]), rough: at(self.rough, matter[1]) }
    }
}

/// The number of the part that most vertices of a triangle have.
fn part_of(geometry: &Geometry, triangle: &[u32]) -> u8 {
    let [a, b, c] = [0, 1, 2].map(|corner| geometry.marks.get(triangle[corner] as usize).map_or(0, |mark| mark[3]));
    if b == c { b } else { a }
}

/// Paints the shaders with two layers of a model, `contents` being its file. If the model is only to be looked at, each look
/// gets a shader of its own; else the shapes stay as they are, and each vertex gets the colour of its part.
pub fn paint(drawables: &mut [Drawable], contents: &[u8], first: usize, looks: &Looks, stores: &mut Stores) {
    let maps = model::shader_textures(contents, first).unwrap_or_default();
    let mut palettes: HashMap<Option<u64>, Option<Palette>> = HashMap::new();
    for (drawable, shaders) in drawables.iter_mut().zip(maps) {
        for (shader, maps) in shaders.iter().enumerate().take(drawable.diffuse.len()) {
            let of = |what: u32| maps.iter().find(|map| map.0 == what).map(|map| map.1);
            let Some(palette) = of(PALETTE) else { continue };
            // a first layer that is a picture is the colour itself
            if of(PLACES).is_some_and(|map| stores.colours(map)) {
                continue;
            }
            let how = drawable.clear.get(shader).copied().unwrap_or(drawn::SOLID);
            if how == drawn::UNSEEN || how == drawn::LAID && of(PICTURE).is_some() {
                continue;
            }
            let Some(palette) = palettes.entry(Some(palette)).or_insert_with(|| Palette::read(stores, Some(palette))) else { continue };
            let places = places(pixels(stores, of(PLACES)), how != drawn::SOLID);
            let matter = between(pixels(stores, of(MATTER)));
            drawable.finish.resize(drawable.diffuse.len(), None);
            drawable.diffuse[shader] = None;
            if stores.viewing {
                split(drawable, shader, looks, palette, &places, matter, of(PLACES).unwrap_or(0), stores);
            } else {
                tint(drawable, shader, looks, palette, &places, matter, of(PLACES).unwrap_or(0), stores);
            }
        }
    }
}

/// The number of a picture that is made of a map: with a row of the palette, or white and only as clear as the map says.
fn number(map: u64, row: Option<(u8, u8)>, clear: bool) -> u64 {
    let what = row.map_or(0x1_0000, |(page, row)| u64::from(page) << 8 | u64::from(row)) | u64::from(clear) << 17 | 0x5E00_0000;
    (map ^ what).wrapping_mul(0x0100_0000_01B3).rotate_left(23) ^ map
}

/// Gives each look a shader. Where a row of the palette runs over a map, or where one can see through it, it gets a picture too.
#[allow(clippy::too_many_arguments)]
fn split(drawable: &mut Drawable, shader: usize, looks: &Looks, palette: &Palette, places: &Places, matter: [f32; 2], map: u64, stores: &mut Stores) {
    let mut slots: Vec<(Look, usize)> = Vec::new();
    let mut geometries = Vec::with_capacity(drawable.geometries.len());
    for geometry in std::mem::take(&mut drawable.geometries) {
        if geometry.shader != shader {
            geometries.push(geometry);
            continue;
        }
        let mut groups: Vec<(Look, Vec<u32>)> = Vec::new();
        for triangle in geometry.indices.chunks_exact(3) {
            let look = looks[part_of(&geometry, triangle) as usize];
            match groups.iter_mut().find(|group| group.0 == look) {
                Some(group) => group.1.extend(triangle),
                None => groups.push((look, triangle.to_vec())),
            }
        }
        let alone = groups.len() == 1;
        let mut whole = Some(geometry);
        for (look, indices) in groups {
            let slot = match slots.iter().find(|slot| slot.0 == look) {
                Some(slot) => slot.1,
                None => {
                    let slot = if slots.is_empty() { shader } else { drawable.shader_like(shader) };
                    slots.push((look, slot));
                    slot
                }
            };
            let part = if alone { whole.take() } else { whole.as_ref().map(|whole| whole.part(&indices)) };
            geometries.extend(part.map(|part| Geometry { shader: slot, ..part }));
        }
    }
    drawable.geometries = geometries;

    let mean = places.mean();
    let mut to_make = Vec::new();
    for (look, slot) in slots {
        let mut finish = look.finish(palette, mean, matter);
        drawable.diffuse[slot] = None;
        let row = if let Colour::Row { page, row } = look.colour { Some((page, row)) } else { None };
        match places {
            Places::One { clear, .. } => finish.colour[3] = clear.unwrap_or(1.0),
            Places::Map { clear, .. } if row.is_some() || clear.is_some() => {
                let hash = number(map, row, clear.is_some());
                if row.is_some() {
                    finish.colour = [1.0; 4];
                }
                drawable.diffuse[slot] = Some(hash);
                if !stores.made(hash) && !to_make.iter().any(|(made, _)| *made == hash) {
                    to_make.push((hash, row.map_or_else(|| vec![[255; 3]; COLUMNS], |(page, row)| palette.row(page, row))));
                }
            }
            Places::Map { .. } => {}
        }
        drawable.finish[slot] = Some(finish);
    }
    if let Places::Map { width, height, green, clear } = places {
        let made: Vec<_> = to_make.into_par_iter().filter_map(|(hash, row)| {
            let bytes: Vec<u8> = green.iter().enumerate().flat_map(|(at, place)| {
                let [red, green, blue] = row[*place as usize * (COLUMNS - 1) / 255];
                [red, green, blue, clear.as_ref().map_or(255, |clear| clear[at])]
            }).collect();
            Some((hash, picture::quick_png(*width as u32, *height as u32, &bytes).ok()?))
        }).collect();
        for (hash, png) in made {
            stores.make(hash, png);
        }
    }
}

/// Gives each vertex the colour of its part, and the shader how most of its parts are. What one can see through gets a white picture
/// that says how much.
#[allow(clippy::too_many_arguments)]
fn tint(drawable: &mut Drawable, shader: usize, looks: &Looks, palette: &Palette, places: &Places, matter: [f32; 2], map: u64, stores: &mut Stores) {
    let finishes: Vec<Finish> = looks.iter().map(|look| look.finish(palette, places.mean(), matter)).collect();
    let mut count = [0usize; 256];
    for geometry in drawable.geometries.iter().filter(|geometry| geometry.shader == shader) {
        geometry.marks.iter().for_each(|mark| count[mark[3] as usize] += 1);
    }
    let most = (0..256).max_by_key(|part| count[*part]).unwrap_or(0);
    let one = (0..256).all(|part| count[part] == 0 || finishes[part].colour == finishes[most].colour);
    for geometry in drawable.geometries.iter_mut().filter(|geometry| geometry.shader == shader && !one) {
        geometry.tints = geometry.marks.iter().map(|mark| std::array::from_fn(|channel| finishes[mark[3] as usize].colour[channel])).collect();
    }
    let mut finish = if one { finishes[most] } else { Finish { colour: [1.0; 4], ..finishes[most] } };
    match places {
        Places::One { clear, .. } => finish.colour[3] = clear.unwrap_or(1.0),
        Places::Map { width, height, clear: Some(clear), .. } => {
            let hash = number(map, None, true);
            if !stores.made(hash) {
                let bytes: Vec<u8> = clear.iter().flat_map(|clear| [255, 255, 255, *clear]).collect();
                if let Ok(png) = picture::quick_png(*width as u32, *height as u32, &bytes) {
                    stores.make(hash, png);
                }
            }
            drawable.diffuse[shader] = Some(hash);
        }
        Places::Map { .. } => {}
    }
    drawable.finish[shader] = Some(finish);
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::vehicle::colours::*;

    #[test]
    fn a_colour_is_the_same_as_light_and_back() {
        assert!((0..=255).all(|number| shown((light(number) * 255.0).round() as u8).abs_diff(number) < 7));
        assert_eq!((shown(0), shown(255), shown(55)), (0, 255, 128));
    }

    #[test]
    fn a_look_lies_between_the_ends_of_its_surface() {
        // a palette with one picture, whose second row goes from black to red
        let mut page = vec![0; 4 * COLUMNS * ROWS];
        (0..COLUMNS).for_each(|column| page[4 * (COLUMNS + column)] = 2 * column as u8);
        let palette = Palette(vec![page]);
        let look = Look { colour: Colour::Row { page: 0, row: 1 }, metal: [0, 255], rough: [51, 153] };
        let finish = look.finish(&palette, 1.0, [0.5, 0.0]);
        assert_eq!(finish.colour, [light(254), 0.0, 0.0, 1.0]);
        assert!((finish.metal - 0.5).abs() < 1e-6 && (finish.rough - 0.2).abs() < 1e-6);
        let plain = |colour| Look { colour, ..look }.finish(&palette, 0.0, [0.0; 2]).colour[0];
        assert_eq!((plain(Colour::Plain([128, 0, 0])), plain(Colour::Light([51, 0, 0]))), (light(128), 0.2));
        assert_eq!(palette.row(7, 0), vec![[128; 3]; COLUMNS]);
    }

    #[test]
    fn a_triangle_is_of_the_part_that_most_of_its_corners_have() {
        let shape = Geometry { marks: vec![[0, 0, 0, 4], [0, 0, 0, 4], [0, 0, 0, 9], [0, 0, 0, 9]], ..Default::default() };
        assert_eq!([[0, 1, 2], [0, 2, 1], [0, 2, 3], [9, 9, 9]].map(|triangle: [u32; 3]| part_of(&shape, &triangle)), [4, 4, 9, 0]);
    }

    #[test]
    fn places_come_from_the_green_of_a_map() {
        assert_eq!((places(None, true).mean(), between(None)), (0.5, [0.5; 2]));
        let map = [[0u8, 51, 0, 255], [255, 153, 0, 255]].concat().repeat(32);
        assert!((places(Some((8, 8, map.clone())), false).mean() - 0.4).abs() < 1e-6);
        assert_eq!(between(Some((8, 8, map))), [0.5, 0.4]);
    }

    /// A grille: its colours come from its parts, its holes from the alpha of its map.
    #[test]
    fn holes_come_from_the_alpha_of_a_map() {
        let bytes = [[0u8, 0, 0, 255], [0, 255, 0, 0]].concat().repeat(32);
        let read = |clear: bool| places(Some((8, 8, bytes.clone())), clear);
        assert!(matches!(read(false), Places::Map { clear: None, .. }));
        assert!(matches!(places(Some((4, 4, vec![0, 0, 0, 51])), true), Places::One { clear: Some(clear), .. } if clear == 0.2));

        let mut page = vec![0; 4 * COLUMNS * ROWS];
        page[..4].copy_from_slice(&[9, 8, 7, 0]);
        let palette = Palette(vec![page]);
        let look = |colour| Look { colour, metal: [0; 2], rough: [0; 2] };
        let looks: Looks = (0..256).map(|part| look(if part == 1 { Colour::Row { page: 0, row: 0 } } else { Colour::Light([255, 0, 0]) })).collect();
        let shape = |part: u8| Geometry { marks: vec![[0, 0, 0, part]; 3], positions: vec![[0.0; 3]; 3], indices: vec![0, 1, 2], ..Default::default() };
        let drawable = || Drawable { geometries: vec![shape(1), shape(2)], diffuse: vec![Some(5)], clear: vec![drawn::HOLES], finish: vec![None], ..Default::default() };
        let pixels = |stores: &mut Stores, hash: Option<u64>| picture::Picture::read(&stores.png(hash.unwrap()).unwrap()).unwrap().rgba()[..8].to_vec();

        // to look at it, each part has a picture: one with a row of the palette, and a white one that its colour goes over
        let (mut one, mut stores) = (drawable(), Stores::default());
        split(&mut one, 0, &looks, &palette, &read(true), [0.0; 2], 77, &mut stores);
        assert_eq!((one.clear.clone(), one.finish[1].unwrap().colour), (vec![drawn::HOLES; 2], [1.0, 0.0, 0.0, 1.0]));
        assert_eq!((pixels(&mut stores, one.diffuse[0]), pixels(&mut stores, one.diffuse[1])), (vec![9, 8, 7, 255, 0, 0, 0, 0], vec![255, 255, 255, 255, 255, 255, 255, 0]));
        // in a file for other programs, each vertex has its colour, and one picture has the holes
        let (mut one, mut stores) = (drawable(), Stores::default());
        tint(&mut one, 0, &looks, &palette, &read(true), [0.0; 2], 77, &mut stores);
        assert_eq!((one.geometries[1].tints[0], pixels(&mut stores, one.diffuse[0])), ([1.0, 0.0, 0.0], vec![255, 255, 255, 255, 255, 255, 255, 0]));
        // a solid part has neither
        tint(&mut one, 0, &looks, &palette, &read(false), [0.0; 2], 77, &mut Stores::default());
        assert_eq!(one.finish[0].unwrap().colour[3], 1.0);
        assert_ne!((number(77, None, true), number(77, Some((0, 0)), true)), (number(77, None, false), number(77, Some((0, 0)), false)));
    }
}
