//! What a vehicle's own model leaves out: the colours of its parts, its wheels, and that its glass is smooth.
//! The game's data about vehicles says which paint and which wheels it comes with (`recipe.rs`); `colours.rs` paints its
//! parts, and `wheels.rs` puts the wheels on.

mod colours;
mod recipe;
mod wheels;

use colours::{Looks, Sources};
use nyxara_core::error::{Context, Result};
use nyxara_core::{exe::Exe, hash::{joaat, name64}, names::Names, platform::Platform, rpf::Archive};
use nyxara_formats::model::{self, Drawable, Finish, More, NO_TEXTURE};
use nyxara_formats::stores::Stores;
use nyxara_formats::surface::id;
use recipe::Data;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

/// The shader of the painted parts, by the hash of its name. Nearly all vehicles have it, and on those that do, other shaders
/// without a texture are for lamps, trims and the like, which have no paint.
const PAINT: u32 = 0x4AA3_8282;
/// The shaders of windows, and of what covers lamps: lenses and clear plastic.
const WINDOWS: [u32; 4] = [id("standard_vehicle_glass"), id("standard_vehicle_glass_crack"), id("standard_vehicle_glass_windshield"), id("standard_vehicle_2lyr_alpha")];
const COVERS: [u32; 4] = [id("standard_vehicle_alpha"), id("standard_vehicle_alpha_secmo"), id("standard_vehicle_alpha_simple"), id("standard_vehicle_iridescence_alpha")];
/// How rough glass is.
const SMOOTH: f32 = 0.05;

/// The endings of the names of a vehicle's finer and coarser models.
const DETAILS: [&str; 2] = ["_hi", "_mid"];

/// The name of a vehicle from that of one of its models, `name` being without a folder or with one.
fn name_of<'a>(platform: &Platform, name: &'a str) -> Option<&'a str> {
    let file = name.rsplit('/').next()?.strip_suffix(platform.ext("ft").as_str())?;
    Some(DETAILS.iter().find_map(|detail| file.strip_suffix(detail)).unwrap_or(file))
}

/// The archive called `inner` in the game's archive `file`.
fn archive(exe: &Exe, game: &Path, file: &str, inner: &str) -> Option<Archive> {
    let open = || -> Result<Archive> {
        let outer = Archive::open(exe, &game.join(file))?;
        let name = name64(inner);
        let entry = outer.entries.iter().find(|entry| entry.name == name && outer.is_archive(entry)).context("it is not in the game's files")?;
        outer.nested(exe, entry, inner)
    };
    open().inspect_err(|error| eprintln!("{inner}: {error:#}")).ok()
}

/// A file of the data about vehicles and the length of its first block; None if there is none with this name.
fn data(exe: &Exe, game: &Path, name: &str) -> Result<Option<(Vec<u8>, usize)>> {
    static ARCHIVE: OnceLock<Option<Archive>> = OnceLock::new();
    let archive = ARCHIVE.get_or_init(|| archive(exe, game, "packs.rpf", "packs/base/data/vehicles/vehicle_metadata"));
    let Some(archive) = archive else { return Ok(None) };
    let name = name64(name);
    let entry = archive.entries.iter().find(|entry| entry.name == name);
    entry.map(|entry| Ok((archive.read(exe, entry)?, entry.first as usize))).transpose()
}

fn own_data(exe: &Exe, game: &Path, vehicle: &str) -> Result<Option<(Vec<u8>, usize)>> {
    data(exe, game, &format!("{vehicle}/vehicleinfo"))
}

/// More of what all vehicles share, which the game loads with its first data.
fn more_shared(exe: &Exe, game: &Path) -> Option<&'static Data<'static>> {
    static BYTES: OnceLock<Option<(Vec<u8>, usize)>> = OnceLock::new();
    static MORE: OnceLock<Option<Data<'static>>> = OnceLock::new();
    let read = || -> Result<(Vec<u8>, usize)> {
        let archive = Archive::open(exe, &game.join("data.rpf"))?;
        let name = name64("data/vehicles/common_vehicle");
        let entry = archive.entries.iter().find(|entry| entry.name == name && !archive.is_archive(entry)).context("it is not in the game's files")?;
        Ok((archive.read(exe, entry)?, entry.first as usize))
    };
    let failed = |error: &nyxara_core::error::Error| eprintln!("the colours that vehicles share cannot be read: {error:#}");
    MORE.get_or_init(|| {
        let (bytes, first) = BYTES.get_or_init(|| read().inspect_err(failed).ok()).as_ref()?;
        Data::read(bytes, *first).inspect_err(failed).ok()
    }).as_ref()
}

/// The vehicle that a model is of or for: the parts that can be put on one are named after it. None for anything else.
fn owner<'a>(exe: &Exe, game: &Path, name: &'a str) -> Option<&'a str> {
    let file = name.rsplit('/').next()?;
    let mut stem = file.split('.').next().unwrap_or(file);
    stem = DETAILS.iter().find_map(|detail| stem.strip_suffix(detail)).unwrap_or(stem);
    loop {
        if data(exe, game, &format!("{stem}/vehicleinfostr")).ok().flatten().is_some() {
            return Some(stem);
        }
        stem = stem.rsplit_once('_')?.0;
    }
}

/// The looks of a vehicle's parts. The last ones asked for are kept.
fn looks(exe: &Exe, game: &Path, vehicle: &str) -> Option<Arc<Looks>> {
    static KNOWN: Mutex<Vec<(String, Option<Arc<Looks>>)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(|broken| broken.into_inner());
    if let Some(kept) = known.iter().find(|kept| kept.0 == vehicle) {
        return kept.1.clone();
    }
    let read = || -> Result<Option<Looks>> {
        let (Some(own), Some(parts)) = (own_data(exe, game, vehicle)?, data(exe, game, &format!("{vehicle}/vehicleinfostr"))?) else { return Ok(None) };
        let (own, parts) = (Data::read(&own.0, own.1)?, Data::read(&parts.0, parts.1)?);
        let shared: Vec<&Data> = [shared(exe, game), more_shared(exe, game)].into_iter().flatten().collect();
        Ok(Sources { own: &own, parts: &parts, shared: &shared }.looks(joaat(vehicle)))
    };
    let found = read().inspect_err(|error| eprintln!("{vehicle}: the colours of its parts cannot be read: {error:#}")).ok().flatten().map(Arc::new);
    if known.len() >= 32 {
        known.remove(0);
    }
    known.push((vehicle.to_string(), found.clone()));
    found
}

/// A vehicle whose colours a wheel gets that is on none: wheels have the same numbers for their parts on all vehicles.
const ANY: &str = "phoenix";

/// The parts that all vehicles share.
fn shared(exe: &Exe, game: &Path) -> Option<&'static Data<'static>> {
    static BYTES: OnceLock<Option<(Vec<u8>, usize)>> = OnceLock::new();
    static SHARED: OnceLock<Option<Data<'static>>> = OnceLock::new();
    let failed = |error: &nyxara_core::error::Error| eprintln!("the parts of the vehicles cannot be read: {error:#}");
    SHARED.get_or_init(|| {
        let bytes = BYTES.get_or_init(|| data(exe, game, "common_vehicle").inspect_err(failed).ok().flatten());
        let (bytes, first) = bytes.as_ref()?;
        Data::read(bytes, *first).inspect_err(failed).ok()
    }).as_ref()
}

fn wheel_models(exe: &Exe, game: &Path) -> Option<&'static Archive> {
    static MODELS: OnceLock<Option<Archive>> = OnceLock::new();
    MODELS.get_or_init(|| archive(exe, game, "levels.rpf", "levels/americas/vehicles/vehicles_wheels")).as_ref()
}

/// The paint that a vehicle comes with: red, green, blue and alpha, as amounts of light and not as a screen counts them.
pub fn paint_of(exe: &Exe, game: &Path, vehicle: &str) -> Result<Option<[u8; 4]>> {
    let Some((bytes, first)) = own_data(exe, game, vehicle)? else { return Ok(None) };
    Ok(Data::read(&bytes, first)?.paint(joaat(vehicle)))
}

/// The same as a screen shows it.
pub fn paint_shown(exe: &Exe, game: &Path, vehicle: &str) -> Result<Option<[u8; 4]>> {
    Ok(paint_of(exe, game, vehicle)?.map(|[red, green, blue, alpha]| [colours::shown(red), colours::shown(green), colours::shown(blue), alpha]))
}

/// Gives the parts of a vehicle's model, or of a model for one, their colours, and makes its glass smooth.
pub fn paint(exe: &Exe, game: &Path, name: &str, contents: &[u8], first: usize, drawables: &mut [Drawable], stores: &mut Stores) {
    let kinds = model::shader_names(contents, first).unwrap_or_else(|error| {
        eprintln!("{name}: its shaders cannot be read: {error:#}");
        Vec::new()
    });
    let layered = model::shader_textures(contents, first).unwrap_or_default();
    let has = |drawable: usize, shader: usize| layered.get(drawable).and_then(|shaders| shaders.get(shader)).is_some_and(|maps| maps.iter().any(|map| map.0 == colours::PALETTE));
    let any = (0..layered.len()).any(|drawable| (0..layered[drawable].len()).any(|shader| has(drawable, shader)));
    let glass = |kind: &u32| WINDOWS.contains(kind) || COVERS.contains(kind);
    if !any && !kinds.iter().flatten().any(|kind| *kind == PAINT || glass(kind)) {
        return;
    }
    let vehicle = owner(exe, game, name);
    if let Some(looks) = looks(exe, game, vehicle.unwrap_or(ANY)).filter(|_| any) {
        colours::paint(drawables, contents, first, &looks, stores);
    }

    let vehicle = name_of(exe.platform, name);
    let paint = || vehicle.and_then(|vehicle| paint_of(exe, game, vehicle).inspect_err(|error| eprintln!("{name}: its paint cannot be read: {error:#}")).ok()?);
    let mut paint_known: Option<Option<[u8; 4]>> = None;
    for (number, drawable) in drawables.iter_mut().enumerate() {
        for shader in 0..kinds.get(number).map_or(0, Vec::len).min(drawable.diffuse.len()) {
            let more = match kinds[number][shader] {
                PAINT => Some(More { coat: [1.0, 0.05], ..More::default() }),
                kind if WINDOWS.contains(&kind) => Some(More { through: 0.8, gloss: Some(1.0), ..More::default() }),
                kind if COVERS.contains(&kind) => Some(More { gloss: Some(1.0), ..More::default() }),
                _ => None,
            };
            if more.is_some() {
                drawable.more.resize(drawable.diffuse.len(), None);
                drawable.more[shader] = more;
            }
            drawable.finish.resize(drawable.diffuse.len(), None);
            let pictured = drawable.diffuse[shader].is_some_and(|hash| hash != NO_TEXTURE);
            if pictured && drawable.finish[shader].is_none() && glass(&kinds[number][shader]) {
                drawable.finish[shader] = Some(Finish { colour: [1.0; 4], metal: 0.0, rough: SMOOTH });
            }
            // what has no colours by its parts, but could have a picture and has none, is painted
            let bare = drawable.diffuse[shader] == Some(NO_TEXTURE) && kinds[number][shader] == PAINT;
            if bare && drawable.finish[shader].is_none() {
                let paint = *paint_known.get_or_insert_with(paint);
                drawable.finish[shader] = paint.map(|paint| Finish { colour: paint.map(|number| f32::from(number) / 255.0), metal: 0.0, rough: 0.4 });
            }
        }
    }
}

/// The rims and tyres that belong on a vehicle's model, at their places; none for a model of something else.
pub fn wheels_of(exe: &Exe, game: &Path, name: &str, contents: &[u8], first: usize, drawables: &[Drawable], names: &Names, mut stores: Option<&mut Stores>) -> Vec<Drawable> {
    let Some(vehicle) = name_of(exe.platform, name) else { return Vec::new() };
    let Some(body) = drawables.iter().find(|drawable| drawable.bones.iter().any(|bone| wheels::Axle::of(bone.hash).is_some())) else { return Vec::new() };
    let mut find = || -> Result<Vec<Drawable>> {
        let Some((own, own_first)) = own_data(exe, game, vehicle)? else { return Ok(Vec::new()) };
        let (Some(shared), Some(models)) = (shared(exe, game), wheel_models(exe, game)) else { return Ok(Vec::new()) };
        let own = Data::read(&own, own_first)?;
        let Some(recipe) = own.recipe(shared, joaat(vehicle)) else { return Ok(Vec::new()) };
        let (Some(rim), Some(tyre)) = (&recipe.rim, &recipe.tyre) else { return Ok(Vec::new()) };
        // the recipe has the coarsest models, and the others have the same names with an ending
        let stem = name.strip_suffix(exe.platform.ext("ft").as_str()).unwrap_or(name);
        let detail = DETAILS.iter().find(|detail| stem.ends_with(**detail));
        let looks = looks(exe, game, vehicle);
        let mut read = |part: &recipe::Part| -> Result<Vec<Drawable>> {
            let same_detail = detail.and_then(|detail| Some(name64(&format!("{}{detail}", names.get(part.model)?))));
            let entry = |name: u64| models.entries.iter().find(|entry| entry.name == name);
            let entry = same_detail.and_then(entry).or_else(|| entry(part.model)).with_context(|| format!("there is no model {:016x}", part.model))?;
            let (contents, first) = (models.read(exe, entry)?, entry.first as usize);
            let mut drawables = model::drawables(&contents, first)?;
            if let (Some(looks), Some(stores)) = (&looks, &mut stores) {
                colours::paint(&mut drawables, &contents, first, looks, stores);
            }
            Ok(drawables)
        };
        let file = model::open(contents, first)?;
        Ok(wheels::all(&file, &body.bones, &recipe, [(rim, &read(rim)?), (tyre, &read(tyre)?)]))
    };
    find().unwrap_or_else(|error| {
        eprintln!("{name}: its wheels cannot be read: {error:#}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    use nyxara_core::platform::XBOX_SERIES;
    use nyxara_formats::models::vehicle::*;

    #[test]
    fn a_model_is_called_like_its_vehicle() {
        for (name, vehicle) in [("picador.zft", Some("picador")), ("cars/picador_hi.zft", Some("picador")), ("picador_mid.zft", Some("picador")), ("picador_hi.zdr", None)] {
            assert_eq!(name_of(&XBOX_SERIES, name), vehicle);
        }
    }
}
