//! Where the drawables of a file are. In a `.zdd` and a `.zft` file they are inside of other structures; they are not
//! looked up there but recognised by what they lead to, which is the same in all kinds of files.

use nyxara_core::resource::Resource;

/// Where the addresses of a drawable's lists of models are, one for each level of detail, the finest first.
pub const LEVELS: [usize; 4] = [0x50, 0x58, 0x60, 0x68];
/// The Ferris wheel has 89 of them.
const MOST_MODELS: u16 = 256;
const MOST_GEOMETRIES: u16 = 1024;

pub struct Buffers {
    pub vertices: usize,
    pub meshlets: usize,
}

pub struct Model {
    pub at: usize,
    pub geometries: Vec<(usize, Buffers)>,
}

pub struct Found {
    pub at: usize,
    pub models: Vec<Model>,
    /// Where its shaders are. One that has none, such as a piece of something that breaks, has those of the first drawable.
    pub shaders: Option<usize>,
}

impl Buffers {
    /// None if there is no geometry at `at`.
    fn of(file: &Resource, at: usize) -> Option<Buffers> {
        let vertices = file.near(at + 8)?;
        let meshlets = file.near(file.near(at + 0x40)?)?;
        // the contents of both are in the second block, and the first also has a description of its columns
        file.far(vertices + 0x18).and(file.far(meshlets + 0x18))?;
        file.near(vertices + 0x40)?;
        Some(Buffers { vertices, meshlets })
    }
}

impl Model {
    fn at(file: &Resource, at: usize) -> Option<Model> {
        let list = file.near(at + 8)?;
        let count = file.get::<u16>(at + 0x36).ok().filter(|count| (1..=MOST_GEOMETRIES).contains(count))?;
        let geometry = |number| {
            let at = file.near(list + 8 * number as usize)?;
            Some((at, Buffers::of(file, at)?))
        };
        Some(Model { at, geometries: (0..count).map(geometry).collect::<Option<_>>()? })
    }
}

/// The models of a drawable at `at` for one level of detail; None if there is no such list.
pub fn models(file: &Resource, at: usize, level: usize) -> Option<Vec<Model>> {
    let level = file.near(at + level)?;
    let list = file.near(level)?;
    let count = file.get::<u16>(level + 8).ok().filter(|count| (1..=MOST_MODELS).contains(count))?;
    (0..count as usize).map(|number| Model::at(file, file.near(list + 8 * number)?)).collect()
}

pub fn search(file: &Resource) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    let mut end = 0;
    for at in (0..file.first.saturating_sub(0x60)).step_by(16) {
        // the coarser lists of a drawable can look like the finest one of another that starts inside of it
        if at < end {
            continue;
        }
        let Some(models) = models(file, at, LEVELS[0]) else { continue };
        let shaders = match file.near(at + 0x10) {
            Some(own) => Some(own),
            None if file.get::<u64>(at + 0x10).is_ok_and(|address| address == 0) => all.first().and_then(|found| found.shaders),
            // this only looks like one
            None => continue,
        };
        all.push(Found { at, models, shaders });
        end = at + LEVELS[3] + 8;
    }
    all
}

/// The names in a `.zdd` file, as hashes; none for another file.
pub fn member_names(bytes: &[u8], first: usize) -> Vec<u32> {
    let file = Resource::new(bytes, first);
    let names = || {
        let (names, _) = (file.near(0x20)?, file.near(0x30)?);
        let [count, shapes] = [0x28, 0x38].map(|at| file.get::<u16>(at).unwrap_or(0));
        (count == shapes).then(|| file.list(names, count.into()).ok())?
    };
    names().unwrap_or_default()
}

/// The names in a `.zdd` file, each with the place that its shape has among the file's `drawables`.
pub fn members(bytes: &[u8], first: usize) -> Vec<(u32, usize)> {
    let file = Resource::new(bytes, first);
    let Some(shapes) = file.near(0x30) else { return Vec::new() };
    let found = search(&file);
    let place = |number: usize| found.binary_search_by_key(&file.near(shapes + 8 * number)?, |found| found.at).ok();
    // either all of them are there, or this is something else
    let names = member_names(bytes, first).into_iter().enumerate();
    names.map(|(number, name)| Some((name, place(number)?))).collect::<Option<_>>().unwrap_or_default()
}
