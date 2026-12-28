//! Every launcher finds the mods in Nyxara's own folder, and is as it was before when they go.

use nyxara_manager::config::own_folder;
use nyxara_manager::handover::Way;
use nyxara_manager::places::{plugin_kind, Plugin};
use nyxara_manager::runners;
use nyxara_manager::tests::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const HOOK: &[u8] = b"MZ ViceHook.dll";
const VISE: &[u8] = b"MZ KERNEL32.dll vise_plugin_init";
const SHVI: &[u8] = b"MZ shvi_plugin_load";
const PLAIN: &[u8] = b"MZ plain";
const STREAM: [&str; 2] = [".zft", ".ztd"];

fn setting(pc: &Computer) -> PathBuf {
    pc.at("APPDATA/app.skuza.vodka/launcher-config.json")
}

fn vodkas_folder(pc: &Computer) -> Value {
    serde_json::from_str::<Value>(&read(setting(pc))).unwrap()["paths"]["modsDir"].clone()
}

/// A folder like the one that the setup of a launcher makes, and ViceHook in Nyxara's folder, put there by hand. Returns the computer and
/// the folder with the program.
fn set_up(kind: &str, vise: bool) -> (Computer, PathBuf) {
    let pc = Computer::bare();
    let (here, mut files) = match kind {
        "VODKA" => {
            put(&setting(&pc), json!({"paths": {"gameDir": "C:/x", "modsDir": ""}, "launch": {"console": "series-s"}}).to_string());
            (pc.at("LOCALAPPDATA/VODKA"), vec!["vodka.exe", "vodka-launcher.exe", "D3D12/D3D12Core.dll", "dlss/nvngx_dlss.dll", "shader-replace/a.cso", "CHANGELOG.md"])
        }
        "larp" => {
            put(&pc.at("Larp/series-x.cmd"), "theirs");
            (pc.at("Larp/bin"), vec!["larp.exe", "shader-replace/a.cso"])
        }
        "VIctory" => (pc.at("LOCALAPPDATA/victory"), vec!["foxhound.exe", "victory.exe"]),
        _ => (pc.at("LOCALAPPDATA/darner"), vec!["darner.exe"]),
    };
    if vise {
        files.extend(["xinput1_4.dll", "vise_core.dll", "vise.ini", "plugins/vise-vfs.asi", "plugins/vise-luau.asi", "scripts/examples/reminder.luau", "Install-VISE.cmd"]);
    }
    for name in files {
        put(&here.join(name), if name.ends_with(".exe") { "LARP_MODS_DIR" } else { "theirs" });
    }
    put(&pc.own().join("mods/ViceHook.dll"), "MZ hook");
    put(&pc.own().join("mods/ViceMenu.asi"), HOOK);
    (pc, here)
}

fn use_it(pc: &Computer, here: &Path) {
    pc.mm.use_runner(&runners::program_in(here).unwrap()).unwrap();
    pc.mm.sync_mods_folder().unwrap();
}

/// The names of what the game would have loaded after a start, by the rules of each launcher.
fn loaded(pc: &Computer, here: &Path, kind: &str) -> BTreeSet<String> {
    let mut folders = match kind {
        "VODKA" => vec![PathBuf::from(vodkas_folder(pc).as_str().unwrap())],
        "larp" => pc.mm.launcher_variables().into_iter().map(|(_, folder)| folder.into()).chain([here.with_file_name("mods")]).collect(),
        _ => Vec::new(),
    };
    folders.retain(|folder| !folder.as_os_str().is_empty());
    folders.push(here.join("mods"));
    let (mut found, mut seen) = (BTreeSet::new(), BTreeSet::new());
    for folder in folders {
        let files: Vec<PathBuf> = disk::list(&folder).unwrap_or_default().into_iter().filter(|path| path.is_file()).collect();
        let has = |name: &str| files.iter().any(|path| disk::name(path).eq_ignore_ascii_case(name));
        if matches!(kind, "VIctory" | "darner") && !has("ViceHook.dll") {
            continue;                                    // these leave plugins to ViceHook
        }
        for path in files.iter().filter(|path| [".asi", ".dll"].contains(&disk::ending(path).as_str())) {
            // without VISE's table such a plugin does nothing
            if seen.insert(disk::name(path).to_lowercase()) && plugin_kind(Some(path)) != Plugin::Vise { found.insert(disk::name(path)); }
        }
        if has("ViceMenu.asi") {
            found.extend(disk::list(folder.join("scripts")).unwrap_or_default().iter().filter(|one| one.join("main.lua").is_file()).map(|one| format!("lua:{}", disk::name(one))));
        }
    }
    if here.join("vise_core.dll").is_file() {
        for (folder, ending) in [("plugins", ".asi"), ("scripts", ".luau")] {
            found.extend(disk::list(here.join(folder)).unwrap_or_default().iter().filter(|path| disk::ending(path) == ending).map(disk::name));
        }
        found.extend(disk::walk(here.join("mods/stream")).iter().filter(|path| STREAM.contains(&disk::ending(path).as_str())).map(disk::name));
        found.extend(["common", "platform", "update"].iter().flat_map(|name| disk::walk(here.join("mods").join(name))).map(|path| disk::below(&path, &here.join("mods"))));
    }
    found
}

/// Name, files in the download, what has to be loaded, and files that have to lie beside something.
type Kind = (&'static str, &'static [(&'static str, &'static [u8])], &'static [&'static str], &'static [(&'static str, &'static str)]);

const KINDS: [Kind; 19] = [
    ("ViceHook plugin", &[("radio.asi", HOOK), ("radio.ini", b"a=1")], &["radio.asi"], &[("radio.asi", "radio.ini")]),
    ("ViceHook plugin in mods", &[("mods/radio.asi", HOOK), ("mods/radio/song.txt", b"x")], &["radio.asi"], &[("radio.asi", "radio/song.txt")]),
    ("ViceHook plugin in plugins", &[("plugins/radio.asi", HOOK), ("plugins/radio.ini", b"a")], &["radio.asi"], &[("radio.asi", "radio.ini")]),
    ("ViceHook plugin in bin", &[("bin/radio.asi", HOOK), ("README.md", b"x"), ("install.bat", b"x")], &["radio.asi"], &[]),
    ("plain plugin", &[("fov.asi", PLAIN)], &["fov.asi"], &[]),
    ("plain plugin for VISE", &[("plugins/fov.asi", PLAIN), ("plugins/fov.ini", b"a")], &["fov.asi"], &[("fov.asi", "fov.ini")]),
    ("VISE plugin", &[("drift.asi", VISE), ("drift.ini", b"a=1")], &["drift.asi"], &[("drift.asi", "drift.ini")]),
    ("VISE plugin in plugins", &[("plugins/drift.asi", VISE), ("plugins/drift/car.json", b"{}")], &["drift.asi"], &[("drift.asi", "drift/car.json")]),
    ("VISE plugin in a folder", &[("plugins/Drift/drift.asi", VISE), ("plugins/Drift/drift.ini", b"a")], &["drift.asi"], &[("drift.asi", "drift.ini")]),
    ("ScriptHook-VI plugin", &[("trainer.asi", SHVI)], &["trainer.asi"], &[]),
    ("Luau script", &[("sleep.luau", b"x")], &["sleep.luau"], &[]),
    ("Luau script in scripts", &[("scripts/sleep.luau", b"x"), ("scripts/lib/help.luau", b"x")], &["sleep.luau"], &[("sleep.luau", "lib/help.luau")]),
    ("Luau script in a folder", &[("scripts/Sleep/sleep.luau", b"x"), ("scripts/Sleep/bed.wav", b"x")], &["sleep.luau"], &[("sleep.luau", "bed.wav")]),
    ("VISE plugin and script", &[("plugins/a.asi", VISE), ("scripts/b.luau", b"x")], &["a.asi", "b.luau"], &[]),
    ("Lua mod", &[("main.lua", b"x"), ("lib/help.lua", b"x")], &["lua:mod"], &[("main.lua", "lib/help.lua")]),
    ("Lua mod in scripts", &[("scripts/garage/main.lua", b"x")], &["lua:garage"], &[]),
    ("models", &[("cheetah.zft", b"x"), ("cheetah.ztd", b"x")], &["cheetah.zft", "cheetah.ztd"], &[]),
    ("models in stream", &[("mods/stream/pack/cheetah.zft", b"x")], &["cheetah.zft"], &[]),
    ("data file", &[("mods/common/data/handling.meta", b"x")], &["common/data/handling.meta"], &[]),
];

fn try_kind(launcher: &str, (name, inside, expected, together): &Kind, wrapped: bool) {
    let what = format!("{name} with {launcher}, in a folder: {wrapped}");
    let (pc, here) = set_up(launcher, true);
    let before = snapshot(&here);
    use_it(&pc, &here);
    let files: Vec<(String, &[u8])> = inside.iter().map(|(file, data)| (format!("{}{file}", if wrapped { "My Mod v1/" } else { "" }), *data)).collect();
    let id = pc.try_add("mod", &files.iter().map(|(file, data)| (file.as_str(), *data)).collect::<Vec<_>>()).unwrap().id;
    pc.mm.set_enabled(&id, true).unwrap();
    assert_eq!(pc.mm.install_into_game().unwrap(), "", "{what}");
    let placed: Vec<PathBuf> = pc.mm.state.journal().unwrap().iter().filter(|entry| entry.mod_id == id).map(|entry| pc.mm.place(&entry.rel).unwrap()).collect();
    let tops: Vec<String> = placed.iter().map(|path| disk::below(path, &pc.own())).collect();
    assert!(tops.iter().all(|rel| ["mods/", "scripts/", "plugins/"].iter().any(|top| rel.starts_with(top))), "{what}: {tops:?}");
    let found = loaded(&pc, &here, launcher);
    assert!(expected.iter().all(|one| found.contains(*one)), "{what}: {found:?} from {tops:?}");
    for (first, second) in *together {
        let place = placed.iter().find(|path| disk::name(path) == *first).unwrap();
        let mut read = disk::walk(&here);
        read.retain(|path| disk::name(path) == *first);
        assert!(read.iter().chain([place]).all(|path| path.with_file_name(second).is_file()), "{what}: {second} is not beside {first}");
    }
    assert_eq!(pc.ready(&id).level, "ok", "{what}: {:?}", pc.ready(&id));
    let now = snapshot(&here);
    assert!(before.iter().all(|(file, data)| now.get(file) == Some(data)), "{what}: a file of the launcher was changed");
    pc.mm.set_enabled(&id, false).unwrap();
    pc.deploy();
    let left: Vec<String> = names(&here).into_iter().filter(|file| !before.contains_key(file)).collect();
    assert!(!placed.iter().any(|path| path.exists()) && !left.iter().any(|file| inside.iter().any(|(one, _)| disk::name(one) == disk::name(file))), "{what}: still there, {left:?}");
    pc.mm.purge().unwrap();
    pc.mm.leave_launcher().unwrap();
    assert_eq!(snapshot(&here), before, "{what}: the launcher is not as it was");
}

#[test]
fn every_kind_of_mod_is_loaded_by_vodka() {
    for kind in &KINDS { for wrapped in [false, true] { try_kind("VODKA", kind, wrapped); } }
}

#[test]
fn every_kind_of_mod_is_loaded_by_larp() {
    for kind in &KINDS { for wrapped in [false, true] { try_kind("larp", kind, wrapped); } }
}

#[test]
fn every_kind_of_mod_is_loaded_by_victory() {
    for kind in &KINDS { for wrapped in [false, true] { try_kind("VIctory", kind, wrapped); } }
}

#[test]
fn every_kind_of_mod_is_loaded_by_darner() {
    for kind in &KINDS { for wrapped in [false, true] { try_kind("darner", kind, wrapped); } }
}

#[test]
fn vodka_is_told_by_its_own_setting() {
    let (pc, here) = set_up("VODKA", false);
    use_it(&pc, &here);
    assert!(pc.mm.way() == Way::Setting && pc.mm.launcher_variables().is_empty() && !here.join("mods").exists());
    let now: Value = serde_json::from_str(&read(setting(&pc))).unwrap();
    assert_eq!(now, json!({"paths": {"gameDir": "C:/x", "modsDir": own_folder().join("mods").to_string_lossy()}, "launch": {"console": "series-s"}}));
    pc.mm.set_mods_folder(Some(&here.join("mods"))).unwrap();        // the user wants the launcher's own folder
    assert_eq!((vodkas_folder(&pc), pc.mm.way()), (json!(""), Way::Nothing));
}

#[test]
fn vodka_gets_links_when_its_setting_cannot_be_used() {
    for why in ["open", "somebody's folder", "never started"] {
        let (pc, here) = set_up("VODKA", false);
        match why {
            "open" => launcher_open(true),
            "never started" => fs::remove_file(setting(&pc)).unwrap(),
            _ => put(&setting(&pc), r#"{"paths": {"modsDir": "D:/mine"}}"#),
        }
        let before = fs::read(setting(&pc)).ok();
        use_it(&pc, &here);
        pc.on("fov", &[("fov.asi", PLAIN)]);
        pc.deploy();
        assert!(pc.mm.way() == Way::Links && fs::read(here.join("mods/fov.asi")).unwrap() == PLAIN, "{why}");
        assert_eq!(fs::read(setting(&pc)).ok(), before, "{why}");
        if why == "open" {                               // closed again: the setting takes over and the links go
            launcher_open(false);
            pc.mm.relink().unwrap();
            assert!(pc.mm.way() == Way::Setting && !here.join("mods").exists());
        }
    }
}

#[test]
fn larp_is_told_when_it_starts() {
    let (pc, here) = set_up("larp", false);
    use_it(&pc, &here);
    assert_eq!(pc.mm.launcher_variables(), [("LARP_MODS_DIR", own_folder().join("mods").to_string_lossy().into_owned())]);
    set_env("LARP_MODS_DIR", Some(Path::new("D:/mine")));            // somebody's own, which has to go on working
    assert!(pc.mm.way() == Way::Links && pc.mm.launcher_variables().is_empty());
    set_env("LARP_MODS_DIR", None);
    put(&here.join("larp.exe"), "MZ an older build");
    assert_eq!(pc.mm.way(), Way::Links);
}

#[test]
fn a_file_that_was_there_before_comes_back() {
    let (pc, here) = set_up("VIctory", false);
    put(&here.join("mods/fov.asi"), "an older one");
    put(&here.join("mods/ViceHook.dll"), "MZ hook");      // the same file as Nyxara's
    use_it(&pc, &here);
    pc.on("fov", &[("fov.asi", PLAIN), ("fov.ini", b"a=1")]);
    pc.deploy();
    assert!(fs::read(here.join("mods/fov.asi")).unwrap() == PLAIN && here.join("mods/fov.ini").is_file());
    pc.mm.set_enabled("fov", false).unwrap();
    pc.deploy();
    assert!(read(here.join("mods/fov.asi")) == "an older one" && !here.join("mods/fov.ini").exists());
    pc.mm.leave_launcher().unwrap();
    assert_eq!(names(&here.join("mods")), ["ViceHook.dll", "fov.asi"]);
}

/// Also on a drive without links, where the files are copies.
#[test]
fn settings_changed_beside_the_launcher_count() {
    for copies in [false, true] {
        let (pc, here) = set_up("darner", false);
        use_it(&pc, &here);
        pc.on("fov", &[("fov.asi", PLAIN), ("fov.ini", b"a=1")]);
        pc.deploy();
        let (place, own) = (here.join("mods/fov.ini"), pc.own().join("mods/fov.ini"));
        assert!(nyxara_manager::windows::same_file(&place, &own));
        if copies {
            fs::remove_file(&place).unwrap();
            put(&place, "a=1");
            pc.mm.relink().unwrap();
            assert!(!nyxara_manager::windows::same_file(&place, &own), "a copy that is still the same stays");
        }
        put(&place.with_file_name("new"), "a=2");        // the way most programs save
        fs::rename(place.with_file_name("new"), &place).unwrap();
        pc.mm.relink().unwrap();
        assert_eq!((read(own.clone()).as_str(), read(place.clone()).as_str()), ("a=2", "a=2"));
        put(&own, "a=3");                                // and the other way round
        pc.mm.relink().unwrap();
        assert_eq!(read(place), "a=3");
    }
}

#[test]
fn the_changed_archives_stay_and_the_loader_is_told_where() {
    let (pc, here) = set_up("VIctory", false);
    use_it(&pc, &here);
    for name in ["nyxara_mods.dll", "nyxara_mods.log", "rpf/levels.rpf", "nyxara/mods.json"] {
        put(&pc.own().join("mods").join(name), "{}");
    }
    pc.mm.relink().unwrap();
    assert_eq!(names(&here.join("mods")), ["ViceHook.dll", "ViceMenu.asi", "nyxara_mods.dll", "nyxara_mods.txt"]);
    assert_eq!(read(here.join("mods/nyxara_mods.txt")), pc.own().join("mods").to_string_lossy());
}

#[test]
fn nothing_is_left_for_a_start_without_mods() {
    let (pc, here) = set_up("VODKA", true);
    let before = snapshot(&here);
    use_it(&pc, &here);
    pc.on("drift", &[("drift.asi", VISE), ("fast.luau", b"x")]);
    pc.deploy();
    assert!(here.join("plugins/drift.asi").is_file());
    pc.mm.mods_aside().unwrap();
    assert!(snapshot(&here) == before && !pc.own().join("mods").exists());
    pc.mm.mods_back().unwrap();
    assert!(["plugins/drift.asi", "scripts/fast.luau"].iter().all(|file| here.join(file).is_file()) && pc.own().join("mods/ViceHook.dll").is_file());
}

/// Mods where the version before put them: in the folders of the launcher.
fn old_setup() -> (Computer, PathBuf) {
    let (mut pc, here) = set_up("VODKA", true);
    use_it(&pc, &here);
    pc.mm.change(|mine| mine.own_folders = false).unwrap();
    pc.mm.set_mods_folder(Some(&here.join("mods"))).unwrap();
    pc.mm.set_vise_folder(&here.to_string_lossy()).unwrap();
    pc.on("radio", &[("radio.asi", HOOK), ("radio.ini", b"a=1")]);
    pc.on("drift", &[("drift.asi", VISE)]);
    pc.mm.put_in_place(&pc.mm.resolve().unwrap(), &pc.mm.mods().unwrap(), false).unwrap();
    for name in ["nyxara_mods.dll", "rpf/levels.rpf", "nyxara/mods.json"] {
        put(&here.join("mods").join(name), "{}");
    }
    put(&here.join("mods/by hand.asi"), PLAIN);
    put(&here.join("mods/radio.ini"), "a=2");
    pc.again().unwrap();
    (pc, here)
}

#[test]
fn mods_of_an_earlier_version_move_in() {
    let (pc, here) = old_setup();
    assert!(here.join("mods/radio.asi").is_file() && here.join("plugins/drift.asi").is_file() && !pc.mm.settings().own_folders);
    assert!(pc.mm.move_in().unwrap() && pc.mm.settings().own_folders && !pc.mm.move_in().unwrap());
    let own = pc.own();
    assert_eq!((pc.mm.settings().mods().unwrap(), vodkas_folder(&pc)), (own.join("mods"), json!(own.join("mods").to_string_lossy())));
    for name in ["mods/radio.asi", "mods/rpf/levels.rpf", "mods/nyxara/mods.json", "mods/nyxara_mods.dll", "plugins/drift.asi"] {
        assert!(own.join(name).is_file(), "{name}");
    }
    assert_eq!(read(own.join("mods/radio.ini")), "a=2");
    assert_eq!(names(&here.join("mods")), ["by hand.asi"], "what Nyxara does not know stays, and is still loaded");
    assert!(nyxara_manager::windows::same_file(&here.join("plugins/drift.asi"), &own.join("plugins/drift.asi")) && pc.pending() == 0);
}

#[cfg(windows)]
#[test]
fn nothing_moves_while_the_game_runs() {
    use std::os::windows::fs::OpenOptionsExt;
    let (pc, here) = old_setup();
    let _game = fs::OpenOptions::new().read(true).share_mode(1).open(here.join("mods/radio.asi")).unwrap();
    assert!(!pc.mm.move_in().unwrap() && !pc.mm.settings().own_folders);
    assert_eq!(pc.mm.settings().mods().unwrap(), here.join("mods"));
    for name in ["mods/radio.asi", "plugins/drift.asi", "mods/rpf/levels.rpf"] {
        assert!(here.join(name).is_file(), "{name}");
    }
}

#[test]
fn a_folder_of_the_user_s_own_choice_stays() {
    let (pc, here) = set_up("VODKA", false);
    let mine = pc.at("My mods/active");
    fs::create_dir_all(&mine).unwrap();
    use_it(&pc, &here);
    pc.mm.set_mods_folder(Some(&mine)).unwrap();
    pc.mm.change(|settings| settings.own_folders = false).unwrap();
    pc.on("fov", &[("fov.asi", PLAIN)]);
    pc.deploy();
    pc.mm.move_in().unwrap();
    assert!(pc.mm.settings().mods().unwrap() == mine && mine.join("fov.asi").is_file());
    assert_eq!((vodkas_folder(&pc), runners::folder_for(&here.join("vodka.exe"))), (json!(mine.to_string_lossy()), here.join("mods")));
}

/// A script that waits for VISE moves beside it as soon as VISE is installed.
#[test]
fn vise_itself_goes_beside_the_launcher_and_then_gets_its_mods() {
    for kind in ["VODKA", "larp"] {
        let (pc, here) = set_up(kind, false);
        use_it(&pc, &here);
        pc.on("sleep", &[("sleep.luau", b"x")]);
        pc.mm.install_into_game().unwrap();
        assert!(pc.ready("sleep").fix == "vise" && !loaded(&pc, &here, kind).contains("sleep.luau"), "{kind}");
        let bundle = pc.try_add("VISE-Runner-Bundle-1.9.0-windows-x64", &[
            ("xinput1_4.dll", b"MZ"), ("vise_core.dll", b"MZ"), ("ViceHook.dll", b"MZ"), ("vise.ini", b"[vise]"), ("profiles/1.0.2.1.json", b"{}"), ("plugins/vise-luau.asi", VISE),
            ("plugins/vise-menu.asi", VISE), ("scripts/examples/reminder.luau", b"x"), ("mods/stream/README.txt", b"x"), ("Install-VISE.cmd", b"x"), ("tools/vise-manage.py", b"x"),
            ("docs/guide.md", b"x"), ("optional/kerosene.zip", b"x"), ("sdk/luau/vise.d.luau", b"x"), ("licenses/VISE.txt", b"x"),
        ]).unwrap();
        pc.mm.set_enabled(&bundle.id, true).unwrap();
        assert_eq!(pc.mm.install_into_game().unwrap(), "");
        let found = loaded(&pc, &here, kind);
        assert!(["vise-luau.asi", "vise-menu.asi", "sleep.luau"].iter().all(|name| found.contains(*name)), "{kind}: {found:?}");
        assert!(pc.mm.settings().vise_dir == here.to_string_lossy() && here.join("profiles/1.0.2.1.json").is_file() && !here.join("tools").exists() && !here.join("Install-VISE.cmd").exists());
        assert!(pc.mm.check_ready(true).unwrap().values().all(|one| one.level == "ok"));
    }
}

#[test]
fn a_copy_of_vise_in_the_downloads_is_not_used() {
    let (pc, here) = set_up("VODKA", true);
    put(&pc.at("Downloads/VISE/vise_core.dll"), "MZ");
    use_it(&pc, &here);
    pc.mm.set_vise_folder(&pc.at("Downloads/VISE").to_string_lossy()).unwrap();
    pc.on("sleep", &[("sleep.luau", b"x")]);
    pc.mm.install_into_game().unwrap();
    assert!(here.join("scripts/sleep.luau").is_file() && !pc.at("Downloads/VISE/scripts").exists());
}

#[test]
fn the_switch_in_vodka_is_noticed() {
    let (pc, here) = set_up("VODKA", true);
    use_it(&pc, &here);
    pc.on("fov", &[("fov.asi", PLAIN)]);
    pc.mm.install_into_game().unwrap();
    assert_eq!(pc.ready("fov").level, "ok");
    let mut now: Value = serde_json::from_str(&read(setting(&pc))).unwrap();
    now["launch"] = json!({"disableNativeMods": true});
    put(&setting(&pc), now.to_string());
    assert_eq!(pc.ready("fov").short, "Switched off in VODKA");
}

#[test]
fn larp_gets_plugins_where_its_vicehook_is() {
    let (pc, here) = set_up("larp", true);
    let above = pc.at("Larp/mods");
    put(&above.join("ViceHook.dll"), "MZ");
    assert_eq!(runners::folder_for(&here.join("larp.exe")), above);
    fs::remove_file(above.join("ViceHook.dll")).unwrap();
    put(&pc.at("LOCALAPPDATA/larp/mods/ViceHook.dll"), "MZ");
    assert_eq!(runners::folder_for(&here.join("larp.exe")), pc.at("LOCALAPPDATA").join("larp/mods"));
}
