//! Where the mods folder is, and the loader in it (`nyxara_mods.dll`). The game takes changed archives only with the
//! loader, as their signatures are no longer right.

use nyxara_core::error::{Context, Result};
use nyxara_engine::mods::{patient, read_json, about};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const LOADER: &str = "nyxara_mods.dll";

/// The programs that run the game on Windows. Each has its own mods folder.
#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum Layer {
    Victory,
    Larp,
    Darner,
    Vodka,
}

static LAYER: OnceLock<Layer> = OnceLock::new();

pub fn set_layer(layer: Layer) {
    LAYER.get_or_init(|| layer);
}

/// The mods folder of the program that was chosen. Without a choice it is Nyxara's own.
pub fn default_root() -> Result<PathBuf> {
    let variable = |name: &str| std::env::var_os(name);
    LAYER.get().map_or_else(|| own_root(variable), |layer| root_of(*layer, variable))
}

/// Nyxara's own mods folder, which it lets every program find.
fn own_root(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let local = variable("LOCALAPPDATA").filter(|value| !value.is_empty());
    let local = local.context("Windows does not say where the user's folder is, so --mods has to say where the mods folder is")?;
    Ok(PathBuf::from(local).join("Nyxara").join("mods"))
}

/// A variable can name the folder of the program, or that of the mods itself. Otherwise the program has one for the user.
fn root_of(layer: Layer, variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let folder = |name: &str| variable(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let (named, local) = match layer {
        Layer::Victory => (folder("VICTORY_HOME").map(|home| home.join("mods")), Some("victory")),
        Layer::Darner => (folder("DARNER_HOME").map(|home| home.join("mods")), Some("darner")),
        Layer::Larp => (None, Some("larp")),
        Layer::Vodka => (folder("LARP_MODS_DIR"), None),
    };
    let own = || Some(folder("LOCALAPPDATA")?.join(local?).join("mods"));
    named.or_else(own).with_context(|| match layer {
        Layer::Vodka => "the mods folder of VODKA is next to vodka.exe, so --mods has to say where that is",
        _ => "Windows does not say where the user's folder is, so --mods has to say where the mods folder is",
    })
}

/// The loader that comes with Nyxara. It lies next to the engine.
fn own() -> Option<PathBuf> {
    nyxara_engine::HOME.get().map(|home| home.join(LOADER)).filter(|file| file.is_file())
}

const LOST: &str = "Nyxara's own copy of it is gone: install Nyxara again";

/// A warning if the loader is not in the mods folder.
pub fn no_loader(root: &Path) -> Option<String> {
    if root.join(LOADER).is_file() {
        return None;
    }
    let help = if own().is_some() { format!("`Nyxara.exe --engine mod loader --mods \"{}\"` puts it there", root.display()) } else { LOST.to_string() };
    Some(format!("the loader {LOADER} is not in {}, and without it the game stops at the first changed archive. {help}", root.display()))
}

/// Puts the loader into the mods folder.
pub fn loader(root: &Path) -> Result<()> {
    let from = own().with_context(|| format!("there is no {LOADER}. {LOST}"))?;
    let (to, other) = copy(&from, root)?;
    println!("the loader is in {}{}", to.display(), if other { ", where another version of it was before" } else { "" });
    Ok(())
}

/// Copies the loader. Also returns whether there was a different one before.
fn copy(from: &Path, root: &Path) -> Result<(PathBuf, bool)> {
    let to = root.join(LOADER);
    let new = std::fs::read(from).with_context(|| format!("reading {}", from.display()))?;
    let other = std::fs::read(&to).is_ok_and(|old| old != new);
    std::fs::create_dir_all(root).and_then(|_| std::fs::write(&to, &new)).with_context(|| format!("writing {}", to.display()))?;
    Ok((to, other))
}

/// Puts Nyxara's own loader in the place of one from another version. While the game runs, that one is in use and stays.
fn renew(own: &Path, root: &Path) {
    let there = root.join(LOADER);
    if matches!((std::fs::read(own), std::fs::read(&there)), (Ok(own), Ok(there)) if own != there) {
        let _ = copy(own, root);
    }
}

/// Older versions had other names for the folder with the mods' files, for the files about them and for the loader. This
/// finds them by what is in them and gives them their new names. It is tried again next time if something is in the way.
pub fn modernize(root: &Path) {
    let items = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|item| item.path()).collect::<Vec<_>>();
    let named = |file: &Path, right: &dyn Fn(&str) -> bool| file.file_name().and_then(|name| name.to_str()).is_some_and(right);

    let folder = root.join(nyxara_engine::mods::FOLDER);
    if !folder.exists() {
        let listed = |old: &Path| read_json(&old.join(nyxara_engine::mods::LIST)).is_ok_and(|list| list["mods"].is_array());
        let old = items(root).into_iter().find(|old| old.join(nyxara_engine::mods::PACKAGES).is_dir() && !named(old, &|name| name == nyxara_engine::mods::ARCHIVES) && listed(old));
        if let Some(old) = old {
            let _ = patient(|| std::fs::rename(&old, &folder));
        }
    }
    for package in items(&folder.join(nyxara_engine::mods::PACKAGES)).into_iter().filter(|package| !package.join(about::FILE).exists()) {
        let old: Vec<PathBuf> = items(&package).into_iter().filter(|file| file.is_file() && named(file, &|name| name.ends_with("-mod.json"))).collect();
        if let [old] = &old[..] {
            let _ = patient(|| std::fs::rename(old, package.join(about::FILE)));
        }
    }
    for file in items(root).into_iter().filter(|file| named(file, &|name| name.to_ascii_lowercase().ends_with(".dll") && !name.eq_ignore_ascii_case(LOADER))) {
        if !is_old_loader(&file) {
            continue;
        }
        let new = root.join(LOADER);
        let gone = match own() {
            None if !new.exists() => patient(|| std::fs::rename(&file, &new)),
            Some(own) if !new.exists() => std::fs::copy(own, &new).and_then(|_| patient(|| std::fs::remove_file(&file))),
            _ => patient(|| std::fs::remove_file(&file)),
        };
        if gone.is_ok() {
            let _ = std::fs::remove_file(file.with_extension("log"));
        }
    }
    if let Some(own) = own() {
        renew(&own, root);
    }
}

/// An older loader has these texts in it, which it writes into its log.
fn is_old_loader(file: &Path) -> bool {
    const LARGEST: u64 = 4 << 20;
    let small = file.metadata().is_ok_and(|about| about.is_file() && about.len() <= LARGEST);
    let bytes = if small { std::fs::read(file).unwrap_or_default() } else { Vec::new() };
    ["archive signature switch", "rebuilt files under"].iter().all(|text| {
        let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(wide.len()).any(|part| part == wide)
    })
}

#[cfg(test)]
mod tests {
    use nyxara_engine::mods::loader::*;
    use nyxara_engine::tests::Folder;

    #[test]
    fn every_program_has_its_mods_folder() {
        let find = |layer, variables: &[(&str, &str)]| {
            let variable = |wanted: &str| variables.iter().find(|(name, _)| *name == wanted).map(|(_, value)| OsString::from(value));
            root_of(layer, variable).ok().map(|root| root.to_string_lossy().replace('\\', "/"))
        };
        let local = ("LOCALAPPDATA", "L:/me");
        for (layer, own, set) in [(Layer::Victory, Some("L:/me/victory/mods"), "V:/mods"), (Layer::Larp, Some("L:/me/larp/mods"), "L:/me/larp/mods"),
            (Layer::Darner, Some("L:/me/darner/mods"), "D:/mods"), (Layer::Vodka, None, "M:/m")] {
            assert_eq!(find(layer, &[local]).as_deref(), own);
            assert_eq!(find(layer, &[local, ("VICTORY_HOME", "V:/"), ("DARNER_HOME", "D:/"), ("LARP_MODS_DIR", "M:/m")]).as_deref(), Some(set));
            assert_eq!(find(layer, &[]), None);
        }
        assert_eq!(find(Layer::Victory, &[local, ("VICTORY_HOME", "")]).as_deref(), Some("L:/me/victory/mods"));
    }

    #[test]
    fn the_loader_gets_into_a_new_folder() {
        let folder = Folder::new();
        let root = folder.0.join("new/mods");
        let warning = no_loader(&root).unwrap();
        assert!(warning.contains(&root.display().to_string()) && warning.contains(LOST));
        let from = folder.file("built.dll", b"one");
        assert_eq!(copy(&from, &root).unwrap(), (root.join(LOADER), false));
        assert!(no_loader(&root).is_none() && !copy(&from, &root).unwrap().1);
        assert!(copy(&folder.file("built.dll", b"two"), &root).unwrap().1);
        assert_eq!(std::fs::read(root.join(LOADER)).unwrap(), b"two");
        assert!(copy(&folder.0.join("none.dll"), &root).is_err());
    }

    #[test]
    fn a_loader_from_another_version_is_replaced() {
        let folder = Folder::new();
        let (own, there) = (folder.file("own.dll", b"new"), folder.0.join(LOADER));
        renew(&own, &folder.0);
        assert!(!there.exists(), "only a mod that needs the loader brings it in");
        folder.file(LOADER, b"old");
        renew(&folder.0.join("none.dll"), &folder.0);
        assert_eq!(std::fs::read(&there).unwrap(), b"old");
        renew(&own, &folder.0);
        assert_eq!(std::fs::read(&there).unwrap(), b"new");
    }

    #[test]
    fn a_folder_with_older_names_gets_the_new_ones() {
        let folder = Folder::new();
        let marks: Vec<u8> = "xarchive signature switch, rebuilt files under".encode_utf16().flat_map(u16::to_le_bytes).collect();
        folder.file("before/mods.json", br#"{"mods": [{"name": "m"}]}"#);
        folder.file("before/packages/m/before-mod.json", b"{}");
        folder.file("before/packages/two/a-mod.json", b"{}");
        folder.file("before/packages/two/b-mod.json", b"{}");
        folder.file("other/mods.json", b"{}");
        folder.file("before_mods.DLL", &marks);
        folder.file("before_mods.log", b"log");
        folder.file("game.dll", &marks[..20]);
        let files = || nyxara_engine::pack::files_in(&folder.0).unwrap().into_iter().map(|(path, _)| path).collect::<Vec<_>>();
        modernize(&folder.0);
        let new = ["game.dll", "nyxara/mods.json", "nyxara/packages/m/nyxara-mod.json", "nyxara/packages/two/a-mod.json", "nyxara/packages/two/b-mod.json", "nyxara_mods.dll", "other/mods.json"];
        assert_eq!(files(), new);
        // one that comes back later goes away
        folder.file("before_mods.dll", &marks);
        modernize(&folder.0);
        assert_eq!(files(), new);
    }
}
