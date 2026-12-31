//! Decodes the files of GTA VI into forms that other programs open, and builds the game's files from those again.
//!
//! `nyxara-core` finds a file and gives its contents. What the contents are is decided here: each folder has the decoders
//! of one kind of file, `convert` picks the one for a file and writes the result, `back` goes the other way.

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_formats;

pub mod back;
pub mod convert;

pub mod animation;
pub mod audio;
pub mod catalogue;
pub mod metadata;
pub mod models;
pub mod textures;
pub mod video;
pub mod world;

// each decoder goes by its own name, wherever its folder is; `animation::animation` has the name of its folder
pub use animation::{cutscene, network, scene};
pub use audio::{awc, opus, sound};
pub use metadata::{dialogue, fxdb, patch, presets, pso, rbf, script, subtitles, texttable};
pub use models::{alembic, breaking, cloth, cover, hair, lettering, looks, model, modeledit, obj, roots, surface, vehicle, wardrobe, weapon, zones};
pub use textures::{dds, font, picture, stores, texture, ttpf};
pub use video::bink;
pub use world::{bound, ground, heightmap, lights, mapedit, navmesh, places, shapes, sizes, survey, weather};
