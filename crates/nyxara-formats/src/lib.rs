//! Decodes the files of GTA VI into forms that other programs open, and builds the game's files from those again.
//!
//! `nyxara-core` finds a file and gives its contents. What the contents are is decided here: each folder has the decoders
//! of one kind of file, `convert` picks the one for a file and writes the result, `back` goes the other way.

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

// each decoder goes by its own name, wherever its folder is
pub use animation::{clip, scene, staging};
pub use audio::{awc, opus, sound};
pub use metadata::{fxdb, patch, pso, rbf, script, texttable};
pub use models::{cover, hair, looks, model, modeledit, roots, surface, vehicle, wardrobe, weapon, zones};
pub use textures::{dds, picture, stores, texture, ttpf};
pub use video::bink;
pub use world::{bound, ground, heightmap, lights, mapedit, navmesh, places, shapes};

pub(crate) use nyxara_core::resource;
pub(crate) use nyxara_core::{safe, Ctx, NoEntry};
#[cfg(test)]
pub(crate) use nyxara_core::testing as tests;
