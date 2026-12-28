//! Save games, profiles, builds of the game and the library itself are never lost.

use nyxara_manager::config::program_dir;
use nyxara_manager::diagnosis::{events_for, last_mentioned_mod};
use nyxara_manager::tests::*;
use serde_json::Value;

/// Save games of the game, and a second profile.
fn with_saves() -> (Computer, PathBuf) {
    let pc = Computer::new();
    let saves = pc.at("Saved Games");
    put(&saves.join("slot/1.sav"), "clean");
    pc.mm.choose_saves(&saves).unwrap();
    pc.mm.active_profile().unwrap();
    pc.mm.profiles.create("chaos", None).unwrap();
    (pc, saves)
}

#[test]
fn each_profile_keeps_its_own_saves() {
    let (pc, saves) = with_saves();
    pc.mm.switch_profile("chaos").unwrap();
    assert_eq!(read(saves.join("slot/1.sav")), "clean", "a new profile goes on from what is there");
    put(&saves.join("slot/1.sav"), "modded");
    put(&saves.join("extra.sav"), "x");
    pc.mm.switch_profile("default").unwrap();
    assert_eq!((names(&saves), read(saves.join("slot/1.sav")).as_str()), (vec!["slot/1.sav".to_string()], "clean"));
    pc.mm.switch_profile("chaos").unwrap();
    assert_eq!((names(&saves).len(), read(saves.join("slot/1.sav")).as_str()), (2, "modded"));
}

#[cfg(windows)]
#[test]
fn saves_in_use_change_nothing_and_leave_no_copy() {
    use std::os::windows::fs::OpenOptionsExt;
    let (pc, saves) = with_saves();
    pc.mm.switch_profile("chaos").unwrap();
    put(&saves.join("slot/1.sav"), "modded");
    let _game = fs::OpenOptions::new().read(true).share_mode(1).open(saves.join("slot/1.sav")).unwrap();
    assert!(pc.mm.switch_profile("default").is_err());
    assert_eq!((pc.mm.settings().active_profile.as_str(), read(saves.join("slot/1.sav")).as_str()), ("chaos", "modded"));
    assert!(!disk::list(pc.at("")).unwrap().iter().any(|path| disk::name(path).contains("nyxara-")));
}

#[test]
fn a_folder_that_holds_something_else_is_never_the_save_folder() {
    let pc = Computer::new();
    refused(pc.mm.choose_saves(&program_dir()), "Nyxara's own folder");
    pc.mm.set_runner(Some(&pc.at("launcher"))).unwrap();
    fs::create_dir_all(pc.mods()).unwrap();
    for folder in [pc.at("launcher"), pc.mods(), pc.mm.paths.root.clone(), pc.mm.paths.staging(), pc.game(), pc.game().join("data")] {
        refused(pc.mm.choose_saves(&folder), "overlap");
    }
    fs::create_dir_all(pc.at("empty")).unwrap();
    refused(pc.mm.choose_saves(&pc.at("empty")), "no save games");
    assert!(pc.mm.settings().saves_dir.is_empty() && !pc.mm.settings().separate_saves);
    // chosen by a version that did not look
    pc.mm.active_profile().unwrap();
    pc.mm.profiles.create("chaos", None).unwrap();
    pc.mm.change(|mine| (mine.saves_dir, mine.separate_saves) = (program_dir().to_string_lossy().into(), true)).unwrap();
    refused(pc.mm.switch_profile("chaos"), "own folder");
    assert_eq!(pc.mm.settings().active_profile, "default");
    assert!(pc.mm.startup_check().unwrap().iter().any(|note| note.contains("Save games for each profile is off")));
    pc.mm.switch_profile("chaos").unwrap();
}

#[test]
fn an_earlier_build_of_the_game_can_be_brought_back() {
    let pc = Computer::new();
    let program = pc.game().join(EXE);
    pc.mm.baseline().unwrap();
    pc.mm.backup_exe().unwrap();
    let old = pc.mm.build().hash;
    put(&program, "EXE-build-2-patched");
    pc.mm.restore_exe(&old).unwrap();
    assert_eq!((read(program.clone()).as_str(), pc.mm.build().hash.as_str(), pc.mm.vault().entries().len()), ("EXE-build-1", old.as_str(), 2), "the newer build was kept as well");
    put(&pc.mm.paths.vault().join(&old[..16]).join("game.exe"), "damaged");
    refused(pc.mm.vault().restore(&old, &program), "damaged");
    assert_eq!(read(program), "EXE-build-1");
}

#[test]
fn the_library_can_move_to_another_drive() {
    let mut pc = Computer::new();
    pc.add("a", &[("a.rpf", b"1")]);
    let (old, new) = (pc.mm.paths.staging(), pc.at("other drive"));
    fs::create_dir_all(&new).unwrap();
    refused(pc.mm.move_staging(&pc.game()), "empty folder");
    pc.mm.move_staging(&new).unwrap();
    assert!(new.join("a/files/a.rpf").is_file() && !old.exists());
    pc.again().unwrap();
    pc.mm.set_enabled("a", true).unwrap();
    pc.deploy();
    assert_eq!(names(&pc.mods()), ["rpf/a.rpf"]);
    pc.mm.purge().unwrap();
    fs::remove_dir_all(&new).unwrap();
    refused(pc.again(), "Reconnect");
}

#[test]
fn profiles_are_apart_and_know_every_mod() {
    let pc = Computer::new();
    pc.on("a", &[("a.rpf", b"1")]);
    pc.add("b", &[("b.rpf", b"1")]);
    pc.mm.profiles.create("gfx", Some("default")).unwrap();
    pc.mm.switch_profile("gfx").unwrap();
    pc.mm.set_enabled("a", false).unwrap();
    pc.mm.set_enabled("b", true).unwrap();
    let mods = pc.mm.mods().unwrap();
    let order = |name: &str| pc.mm.resolve_in(name, &mods).unwrap().order;
    assert_eq!((order("default"), order("gfx")), (vec!["a".to_string()], vec!["b".to_string()]));
    pc.add("c", &[("c.rpf", b"1")]);
    let known = pc.mm.profiles.load_with("default", &pc.mm.mods().unwrap()).unwrap();
    assert!(known.mods.iter().any(|entry| entry.id == "c" && !entry.enabled), "a new mod is off everywhere");
    pc.mm.remove_mod("b").unwrap();
    assert!(!pc.mm.profiles.load("gfx").unwrap().mods.iter().any(|entry| entry.id == "b"));
    assert!(pc.mm.profiles.create("../evil", None).is_err() && pc.mm.profiles.delete("default").is_err());
}

#[test]
fn a_profile_can_be_given_to_somebody_else() {
    let pc = Computer::new();
    pc.on("a", &[("a.rpf", b"1")]);
    pc.mm.profiles.export("default", &pc.at("p.json"), &pc.mm.mods().unwrap()).unwrap();
    let pack: Value = serde_json::from_str(&read(pc.at("p.json"))).unwrap();
    assert_eq!((pack["format"].as_str(), pack["mods"][0]["version"].as_str()), (Some("g6pack"), Some("1.0")));
    assert_eq!(pack["mods"][0]["sha256"]["a.rpf"].as_str().unwrap(), pc.mm.get_mod("a").unwrap().files["a.rpf"].sha);
    assert_eq!(pc.mm.profiles.import(&pc.at("p.json")).unwrap(), "default 2");
    put(&pc.mm.paths.profiles().join("shared.json"), r#"{"runner_id": "missing", "mods": []}"#);
    refused(pc.mm.switch_profile("shared"), "missing");
    assert_eq!(pc.mm.settings().active_profile, "default");
}

#[test]
fn the_order_of_mods_can_be_changed() {
    let pc = Computer::new();
    for name in ["a", "b", "c"] { pc.add(name, &[(&format!("{name}.rpf"), b"1")]); }
    let order = || pc.mm.active_profile().unwrap().mods.into_iter().map(|entry| entry.id).collect::<Vec<_>>().join("");
    pc.mm.edit_profile(|profile| profile.reorder(&["c", "a", "b"].map(String::from))).unwrap();
    assert_eq!(order(), "cab");
    pc.mm.edit_profile(|profile| profile.shift("b", -1)).unwrap();
    assert_eq!(order(), "cba");
}

#[test]
fn a_crash_names_the_mod_that_came_last() {
    let pc = Computer::new();
    pc.on("a", &[("traffic.asi", b"1")]);
    pc.on("b", &[("scripts/hud/main.lua", b"1")]);
    pc.add("c", &[("off.asi", b"1")]);
    let lines = ["loading traffic.asi", "loading scripts/hud/main.lua", "FATAL access violation", "skipped off.asi"].map(String::from);
    let (mods, order) = (pc.mm.mods().unwrap(), pc.mm.resolve().unwrap().order);
    assert_eq!(last_mentioned_mod(lines.iter().map(String::as_str), &mods, &order).map(|lead| lead.id), Some("b".to_string()));
    assert!(last_mentioned_mod(["nothing"].into_iter(), &mods, &order).is_none());
    assert_eq!(events_for("Event[0]:\n  Faulting application name: other.exe\nEvent[1]:\n  Faulting application name: Game.exe\n", "game.exe"), ["Faulting application name: Game.exe"]);
}

#[test]
fn damaged_settings_and_a_damaged_library_are_no_end() {
    let mut pc = Computer::new();
    pc.add("a", &[("a.rpf", b"1")]);
    let (settings, library) = (pc.mm.paths.settings(), pc.mm.paths.db());
    put(&settings, r#"{"game_dir": "D:/Game", "look": "#);
    pc.again().unwrap();
    assert!(pc.mm.settings().game_dir.is_empty() && pc.mm.mods().unwrap().contains_key("a"));
    let root = pc.mm.paths.root.clone();
    drop(pc.mm);
    put(&library, "this is no database, and it is long enough to be looked at as one".repeat(20));
    assert!(nyxara_manager::state::is_damaged(&Manager::open(root).err().unwrap()));
}
