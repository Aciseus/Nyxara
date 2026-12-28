//! Kinds of mods, loaders in the game folder, and new versions of installed mods.

use indexmap::IndexMap;
use nyxara_core::error::Result;
use nyxara_manager::catalog::{is_project_of, FOUNDATIONS};
use nyxara_manager::disk;
use nyxara_manager::downloads::{self, Release};
use nyxara_manager::manifest::cmp_version;
use nyxara_manager::places::is_vise;
use nyxara_manager::records::Mod;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub const CATEGORIES: [&str; 9] = ["Vehicles", "Tools", "Player", "Scripts", "Paint Jobs", "Maps", "Weapons", "Graphics", "Miscellaneous"];

/// The kind as it is called now, for one that an older version wrote.
pub fn category_now(name: &str) -> &str {
    match name {
        "Visuals" => "Graphics",
        "Audio" | "Overhauls" | "Other" => "Miscellaneous",
        _ => name,
    }
}

/// Names of Windows DLLs that loaders commonly take to get started with the game.
pub const PROXY_DLLS: [&str; 6] = ["dinput8.dll", "dsound.dll", "version.dll", "winmm.dll", "winhttp.dll", "xinput1_4.dll"];
/// A mod made of one of these is loaded by the program in whose folder it is, and by nothing else.
pub const BESIDE_DLLS: [&str; 8] = ["dxgi.dll", "d3d11.dll", "d3d12.dll", "dinput8.dll", "dsound.dll", "version.dll", "winmm.dll", "xinput1_4.dll"];
const UPSCALERS: [(&str, &str); 5] = [("nvngx_", "NVIDIA DLSS"), ("sl.", "NVIDIA Streamline"), ("libxe", "Intel XeSS"), ("amd_fidelityfx", "AMD FSR"), ("ffx_", "AMD FSR")];

/// Whether a file is a script hook or a loader, going by its name.
pub fn is_hook(name: &str) -> bool {
    pattern!(r"(?i)(script.?hook|vicehook|asi.?loader|modloader|nyxara_mods)").is_match(name)
}

pub fn guess_category<'a>(name: &str, files: impl IntoIterator<Item = &'a str>, has_scripts: bool) -> &'static str {
    let files: Vec<&str> = files.into_iter().collect();
    let all = [&[name], &files[..]].concat().join(" ");
    let words = pattern!(r"[_\W]+").replace_all(&all, " ").to_lowercase();
    let has = |endings: &[&str]| files.iter().any(|rel| endings.contains(&disk::ending(rel).as_str()));
    if has(&[".awc", ".wav", ".mp3", ".ogg", ".flac"]) || pattern!(r"\b(audio|radio|sounds?|music)\b").is_match(&words) {
        "Miscellaneous"
    } else if has(&[".fx", ".hlsl", ".glsl", ".shader", ".cube"]) || pattern!(r"\b(visuals?|shaders?|reshade|timecycle|textures?|graphics|weather|reflections?)\b").is_match(&words) {
        "Graphics"
    } else if has(&[".ymap", ".ytyp", ".ybn"]) || pattern!(r"\b(maps?|interiors?|buildings?|mlo)\b").is_match(&words) {
        "Maps"
    } else if has(&[".yft"]) || pattern!(r"\b(vehicles?|cars?|bikes?|boats?|handling|carcols|carvariations)\b").is_match(&words) {
        "Vehicles"
    } else if has_scripts {
        "Scripts"
    } else {
        "Miscellaneous"
    }
}

/// Whether a mod belongs beside the program that runs the game, instead of in a mods folder.
pub fn sits_beside(one: &Mod) -> bool {
    let names: Vec<String> = one.files.keys().map(|rel| rel.to_lowercase()).collect();
    is_vise(names.iter().map(String::as_str))
        || names.iter().any(|name| BESIDE_DLLS.contains(&name.as_str())) && !names.iter().any(|name| name.ends_with(".asi") || name == "vicehook.dll")
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Framework {
    pub file: String,
    pub kind: String,
}

/// Script hooks and loaders in a folder.
pub fn find_frameworks(folder: Option<&Path>) -> Vec<Framework> {
    let files = folder.and_then(|folder| disk::list(folder).ok()).unwrap_or_default();
    files.iter().filter(|path| path.is_file()).filter_map(|path| {
        let (file, name) = (disk::name(path), disk::name(path).to_lowercase());
        if !matches!(disk::ending(path).as_str(), ".dll" | ".asi") || name.ends_with("_xbox.dll") {
            return None;                                 // the last ones are part of the game itself, such as amd_fidelityfx_upscaler_xbox.dll
        }
        let kind = if name == "nyxara_mods.dll" {
            "Archive loader, used by the RPF Manager".into()
        } else if is_hook(&name) {
            "Script hook or loader".into()
        } else if PROXY_DLLS.contains(&name.as_str()) {
            "System DLL replacement, usually an ASI loader".into()
        } else if let Some((_, maker)) = UPSCALERS.iter().find(|(start, _)| name.starts_with(start)) {
            format!("{maker} upscaling file")
        } else if name.ends_with(".asi") {
            "ASI plugin".into()
        } else {
            return None;
        };
        Some(Framework { file, kind })
    }).collect()
}

/// The project whose files were installed under this mod's name by a Nyxara before 1.0.2, such as VISE for a mod that needs VISE.
pub fn other_package(one: &Mod) -> Option<&str> {
    let (repo, title) = (one.origin("repo"), one.origin("title"));
    (FOUNDATIONS.contains(&repo.to_lowercase().as_str()) && !title.is_empty() && !is_project_of(repo, title, "")).then_some(repo)
}

/// GitHub project that a mod's new versions come from, or nothing.
pub fn repo_of(one: &Mod) -> &str {
    let from_page = if other_package(one).is_some() { "" } else { one.origin("repo") };
    [one.github.as_str(), from_page].into_iter().find(|repo| downloads::is_repo(repo)).unwrap_or("")
}

fn site_of(url: &str) -> String {
    let host = nyxara_manager::net::Url::parse(url).ok().and_then(|url| url.host_str().map(String::from)).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

/// Where new versions of a mod are looked for, as people say it: a GitHub project, or the site of its page.
pub fn source_of(one: &Mod) -> String {
    match repo_of(one) {
        "" => site_of(one.origin("url")),
        repo => format!("github.com/{repo}"),
    }
}

/// `mark` is what the source shows now and `before` what it showed when the mod was first looked up. That is how a mod whose file does
/// not say its version still hears about a new one.
fn is_newer(latest: &str, mark: &str, installed: &str, before: &str) -> bool {
    if !matches!(installed, "" | "0") && !latest.is_empty() {
        return cmp_version(latest, installed).is_gt();
    }
    !before.is_empty() && !mark.is_empty() && mark != before
}

/// What the page of a mod shows at the moment.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub version: String,
    pub notes: String,
    pub date: String,
    pub size: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Update {
    #[serde(rename = "mod")]
    pub id: String,
    pub installed: String,
    pub latest: String,
    pub update: bool,
    pub notes: String,
    pub url: String,
    pub release: Option<Release>,
    pub error: String,
    pub pinned: bool,
    pub from: String,
}

/// {mod: [source, what it showed the first time]}, kept between checks.
pub type Seen = IndexMap<String, (String, String)>;

/// What this source showed the first time that this mod was looked up there.
fn first(seen: &mut Seen, key: &str, source: &str, mark: &str) -> String {
    if !mark.is_empty() && seen.get(key).is_none_or(|(known, _)| known != source) {
        seen.insert(key.into(), (source.into(), mark.into()));
    }
    seen.get(key).filter(|(known, _)| known == source).map(|(_, mark)| mark.clone()).unwrap_or_default()
}

/// Look for newer versions. Every project is asked once, however many mods come from it. A mod with a GitHub project and a page is
/// looked up in both, and the newer one counts.
pub fn check_updates(mods: &IndexMap<String, Mod>, pages: &HashMap<String, Shown>, seen: &mut Seen, ask: impl Fn(&str) -> Result<Vec<Release>>) -> Vec<Update> {
    seen.retain(|key, _| mods.contains_key(key.strip_suffix("#file").unwrap_or(key)));
    let (mut results, mut asked) = (Vec::new(), HashMap::<String, Result<Vec<Release>, String>>::new());
    for (id, one) in mods {
        let (repo, url) = (repo_of(one), one.origin("url"));
        let page = pages.get(url);
        if repo.is_empty() && page.is_none() {
            continue;
        }
        let mut entry = Update { id: id.clone(), installed: one.version.clone(), url: url.into(), pinned: one.pinned, from: source_of(one), ..Default::default() };
        if !repo.is_empty() {
            entry.url = format!("https://github.com/{repo}/releases");
            match asked.entry(repo.into()).or_insert_with(|| ask(repo).map_err(|error| error.to_string())) {
                Err(error) => entry.error = error.clone(),
                Ok(found) => if let Some(release) = downloads::newest(found) {
                    let tag = one.origin("tag");
                    let installed = if tag.is_empty() { &one.version } else { tag };
                    entry.latest = release.version.clone();
                    entry.update = is_newer(&release.version, &release.version, installed, &first(seen, id, &format!("github:{repo}"), &release.version));
                    entry.notes = downloads::notes_since(found, release, installed);
                    entry.release = Some(release.clone());
                },
            }
        }
        if let Some(page) = page.filter(|_| !entry.update) {
            // an author can put a new file on the page and forget GitHub, or the other way round
            let mark = format!("{} {}", page.version, page.date).trim().to_string();
            let before = if repo.is_empty() || entry.latest.is_empty() { first(seen, id, &format!("page:{url}"), &mark) } else { String::new() };
            let from_page = |entry: &mut Update, latest: &str, notes: &str| {
                *entry = Update { latest: latest.into(), update: true, notes: notes.into(), release: None, url: url.into(), error: String::new(), from: site_of(url), ..entry.clone() };
            };
            if is_newer(&page.version, &mark, &one.version, &before) {
                from_page(&mut entry, if page.version.is_empty() { &page.date } else { &page.version }, &page.notes);
            } else if !page.size.is_empty() && cmp_version(&page.version, &one.version).is_eq()
                && first(seen, &format!("{id}#file"), &format!("file:{url} {}", page.version), &page.size) != page.size {
                // the same version number, but another file: some authors replace it without counting up
                from_page(&mut entry, &page.version, if page.notes.is_empty() { "The author replaced the file of this version." } else { &page.notes });
            } else if entry.latest.is_empty() {
                (entry.latest, entry.notes) = (page.version.clone(), page.notes.clone());
            }
        }
        results.push(entry);
    }
    results
}
