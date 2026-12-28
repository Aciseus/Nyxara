//! Which folder of a launcher each file of a mod belongs to.
//!
//! Checked against the source code of the loaders (December 2026):
//!
//! - VODKA: `mods` beside vodka.exe. Every .dll and .asi directly in it, nothing from the folders in there.
//! - larp: `mods` beside its bin folder, then `bin/mods`, then `%LOCALAPPDATA%/larp/mods`. The same rule.
//! - ViceHook: the .asi files beside ViceHook.dll, and `scripts/<mod>/main.lua` beside ViceMenu.asi.
//! - VISE: beside vodka.exe or larp.exe: `plugins/*.asi` and `scripts/*.luau`, nothing from the folders in there. Its vise-vfs.asi
//!   also reads `mods/stream` (single models and textures) and `mods/common`, `mods/platform`, `mods/update` (data files).

// This file is public (`docs/public_repo/code/places.rs` is a copy), so it uses nothing but Rust itself. Its tests are at the end.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

pub const VISE_CORE: &str = "vise_core.dll";
/// What VISE looks for in a plugin: its own kind, and that of ScriptHook-VI.
const VISE_MARKS: [&[u8]; 2] = [b"vise_plugin_init", b"shvi_plugin_load"];
const STREAM: [&str; 12] = [".zft", ".zdr", ".ztd", ".zcd", ".zdd", ".zbn", ".zmap", ".ztyp", ".zmt", ".znv", ".zpt", ".zbft"];
const MOUNTS: [&str; 3] = ["common/", "platform/", "update/"];
/// What VISE needs at run time. Its tools, samples for developers and installers stay out.
const VISE_FILES: [&str; 5] = ["xinput1_4.dll", VISE_CORE, "vicehook.dll", "vise.ini", "vicehook.ini"];
const VISE_FOLDERS: [&str; 5] = ["profiles/", "plugins/", "scripts/", "mods/", "licenses/"];

pub fn contains(data: &[u8], word: &[u8]) -> bool {
    data.windows(word.len()).any(|part| part == word)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plugin {
    Vise,
    /// Needs ViceHook.
    Hook,
    Plain,
    /// There is nothing to look at.
    Unknown,
}

/// What a plugin is made for. Nothing is run.
pub fn plugin_kind(path: Option<&Path>) -> Plugin {
    static KNOWN: LazyLock<Mutex<HashMap<(PathBuf, u64, Option<SystemTime>), Plugin>>> = LazyLock::new(Default::default);
    let Some((path, about)) = path.and_then(|path| Some((path, path.metadata().ok()?))) else { return Plugin::Unknown };
    if about.len() >= 256 << 20 {
        return Plugin::Unknown;
    }
    let key = (path.to_path_buf(), about.len(), about.modified().ok());
    if let Some(known) = KNOWN.lock().ok().and_then(|known| known.get(&key).copied()) {
        return known;
    }
    let Ok(data) = std::fs::read(path) else { return Plugin::Unknown };
    let kind = if VISE_MARKS.iter().any(|mark| contains(&data, mark)) { Plugin::Vise } else if contains(&data.to_ascii_lowercase(), b"vicehook.dll") { Plugin::Hook } else { Plugin::Plain };
    if let Ok(mut known) = KNOWN.lock() { known.insert(key, kind); }
    kind
}

/// Whether this is VISE itself rather than a mod for it.
pub fn is_vise<'a>(files: impl IntoIterator<Item = &'a str>) -> bool {
    files.into_iter().any(|rel| rel.eq_ignore_ascii_case(VISE_CORE))
}

pub fn part_of_vise(rel: &str) -> bool {
    let low = rel.to_lowercase();
    VISE_FILES.contains(&low.as_str()) || VISE_FOLDERS.iter().any(|start| low.starts_with(start))
}

/// Takes these beginnings off a path, one after the other.
fn cut<'a>(mut rel: &'a str, starts: &[&str]) -> &'a str {
    for start in starts.iter().filter(|start| !start.is_empty()) {
        if rel.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start) || head.to_lowercase() == start.to_lowercase()) {
            rel = &rel[start.len()..];
        }
    }
    rel
}

/// The folder of the file that lies highest, with a / at its end.
fn folder(files: &[&str]) -> String {
    let top = files.iter().map(|rel| rel.rsplit_once('/').map_or("", |(folder, _)| folder)).min_by_key(|folder| (folder.matches('/').count() + usize::from(!folder.is_empty()), *folder)).unwrap_or("");
    if top.is_empty() { String::new() } else { format!("{top}/") }
}

/// What has to be known about a whole mod before one of its files can be placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Folder its .luau files lie in, to be cut off.
    pub scripts: Option<String>,
    /// The same for the plugins that VISE loads, and for those that go into the mods folder.
    pub plugins: Option<String>,
    pub hooked: Option<String>,
}

impl Layout {
    /// `files` are the places inside the mod, `source` gives the file on the disk for one of them.
    pub fn of<'a>(files: impl IntoIterator<Item = &'a str>, source: impl Fn(&str) -> Option<PathBuf>) -> Self {
        let (mut luau, mut vise, mut other) = (Vec::new(), Vec::new(), Vec::new());
        for rel in files {
            let low = rel.to_lowercase();
            if low.ends_with(".luau") {
                luau.push(cut(rel, &["vise/", "scripts/"]));
            } else if low.ends_with(".asi") {
                let (kind, rest) = (plugin_kind(source(rel).as_deref()), cut(rel, &["vise/"]));
                // a plain plugin works in both. Its author's folder says which one was meant.
                let for_vise = kind == Plugin::Vise || kind != Plugin::Hook && rest.to_lowercase().starts_with("plugins/");
                if for_vise { &mut vise } else { &mut other }.push(cut(rest, &["mods/", "plugins/"]));
            }
        }
        let of = |files: Vec<&str>| (!files.is_empty()).then(|| folder(&files));
        Self { scripts: of(luau), plugins: of(vise), hooked: of(other) }
    }
}

fn is_stream(low: &str) -> bool {
    STREAM.iter().any(|ending| low.ends_with(ending))
}

/// Files that only VISE can load.
pub fn needs_vise(rel: &str, source: Option<&Path>) -> bool {
    let low = rel.to_lowercase();
    let low = cut(&low, &["mods/"]);
    low.ends_with(".luau") || is_stream(low) || MOUNTS.iter().any(|start| low.starts_with(start)) || low.ends_with(".asi") && plugin_kind(source) == Plugin::Vise
}

/// Place beside vise_core.dll, or nothing when the file belongs into the launcher's mods folder.
pub fn in_vise(rel: &str, one: &Layout, source: Option<&Path>) -> Option<String> {
    let rest = cut(rel, &["vise/"]);
    let (inner, low) = (cut(rest, &["mods/"]), rest.to_lowercase());
    if is_stream(&low) {
        return Some(format!("mods/stream/{}", cut(inner, &["stream/"])));
    }
    if MOUNTS.iter().any(|start| inner.to_lowercase().starts_with(start)) {
        return Some(format!("mods/{inner}"));
    }
    let as_plugin = |folder: &str| Some(format!("plugins/{}", cut(cut(inner, &["plugins/"]), &[folder])));
    if low.ends_with(".asi") {
        return one.plugins.as_deref().filter(|_| plugin_kind(source) != Plugin::Hook).and_then(as_plugin);
    }
    if low.starts_with("scripts/") && one.scripts.is_some() || low.ends_with(".luau") {
        return Some(format!("scripts/{}", cut(cut(rest, &["scripts/"]), &[one.scripts.as_deref().unwrap_or("")])));
    }
    if let Some(folder) = one.plugins.as_deref().filter(|_| low.starts_with("plugins/") || one.hooked.is_none()) {
        return as_plugin(folder);                        // settings and pictures stay with their plugin
    }
    one.scripts.as_deref().filter(|_| one.hooked.is_none()).map(|folder| format!("scripts/{}", cut(inner, &[folder])))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOK: &[u8] = b"MZ ViceHook.dll";
    const VISE: &[u8] = b"MZ vise_plugin_init";
    const SHVI: &[u8] = b"MZ shvi_plugin_load";
    const PLAIN: &[u8] = b"MZ plain";
    const OTHER: &[u8] = b"";

    /// Name of the case; what a mod holds; and where each file has to be, counted from the folder with vise_core.dll. Nothing: not beside
    /// VISE. Nyxara then puts it into the mods folder of the launcher.
    type Case = (&'static str, &'static [(&'static str, &'static [u8], Option<&'static str>)]);

    /// Add your case here, then change the code above until it passes.
    const CASES: [Case; 12] = [
        ("a plugin for ViceHook", &[("radio.asi", HOOK, None), ("radio.ini", OTHER, None)]),
        ("the same in a plugins folder", &[("plugins/radio.asi", HOOK, None)]),
        ("a plain plugin", &[("fov.asi", PLAIN, None)]),
        ("a plain plugin that its author packed for VISE", &[("plugins/fov.asi", PLAIN, Some("plugins/fov.asi")), ("plugins/fov.ini", OTHER, Some("plugins/fov.ini"))]),
        ("a plugin for VISE with its settings", &[("drift.asi", VISE, Some("plugins/drift.asi")), ("drift.ini", OTHER, Some("plugins/drift.ini"))]),
        ("one in a folder of its own", &[("plugins/Drift/drift.asi", VISE, Some("plugins/drift.asi")), ("plugins/Drift/a.json", OTHER, Some("plugins/a.json"))]),
        ("a plugin for ScriptHook-VI", &[("trainer.asi", SHVI, Some("plugins/trainer.asi"))]),
        ("a Luau script with a library", &[("scripts/sleep.luau", OTHER, Some("scripts/sleep.luau")), ("scripts/lib/help.luau", OTHER, Some("scripts/lib/help.luau"))]),
        ("a Luau script in a folder", &[("scripts/Sleep/sleep.luau", OTHER, Some("scripts/sleep.luau")), ("scripts/Sleep/bed.wav", OTHER, Some("scripts/bed.wav"))]),
        ("a Lua mod for ViceHook", &[("scripts/garage/main.lua", OTHER, None)]),
        ("a model", &[("cheetah.zft", OTHER, Some("mods/stream/cheetah.zft"))]),
        ("a data file", &[("mods/common/data/handling.meta", OTHER, Some("mods/common/data/handling.meta"))]),
    ];

    #[test]
    fn every_case() {
        let top = std::env::temp_dir().join(format!("nyxara_places_{}", std::process::id()));
        for (number, (name, files)) in CASES.iter().enumerate() {
            let place = |rel: &str| top.join(number.to_string()).join(rel);
            for (rel, data, _) in *files {
                std::fs::create_dir_all(place(rel).parent().unwrap()).unwrap();
                std::fs::write(place(rel), data).unwrap();
            }
            let one = Layout::of(files.iter().map(|(rel, ..)| *rel), |rel| Some(place(rel)));
            for (rel, _, expected) in *files {
                let found = in_vise(rel, &one, Some(&place(rel)));
                assert_eq!(found.as_deref(), *expected, "{name}: {rel}");
                assert!(!found.is_some_and(|found| found.starts_with('/') || found.split('/').any(|part| part == "..")), "{name}: {rel} leaves its folder");
            }
        }
        std::fs::remove_dir_all(top).unwrap();
    }

    #[test]
    fn vise_itself() {
        assert!(is_vise(["vise_core.dll", "vise.ini"]) && part_of_vise("plugins/vise-menu.asi") && !part_of_vise("tools/vise-manage.py"));
    }
}
