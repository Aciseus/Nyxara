//! Mods go into the mods folder of the launcher and out again, and nothing else changes.

use nyxara_manager::deployer::{Action, InUse, ASIDE};
use nyxara_manager::tests::*;

#[test]
fn the_game_folder_stays_as_it_is_and_the_mods_folder_is_emptied_again() {
    let pc = Computer::new();
    pc.mm.baseline().unwrap();
    let before = snapshot(&pc.game());
    pc.on("a", &[("settings.ini", b"A"), ("data/new/a.rpf", b"A")]);
    pc.on("b", &[("settings.ini", b"B"), ("data/common.rpf", b"B")]);
    let plan = pc.deploy();
    assert_eq!(snapshot(&pc.game()), before);
    // it would replace a file of the game: left out
    assert!(plan.iter().filter(|item| item.action == Action::GameFile).all(|item| item.file == "settings.ini") && plan.iter().any(|item| item.action == Action::GameFile));
    assert_eq!(read(pc.mods().join("rpf/data/common.rpf")), "B");
    assert!(pc.mods().join("rpf/data/new/a.rpf").is_file() && !pc.mods().join("settings.ini").exists());
    assert_eq!(pc.mm.integrity().unwrap(), []);
    pc.mm.purge().unwrap();
    assert_eq!((snapshot(&pc.game()), names(&pc.mods())), (before, vec![]));
    assert_eq!(pc.mm.verify().unwrap(), []);
}

#[test]
fn without_a_launcher_mods_wait_in_nyxara_s_own_folder() {
    let pc = Computer::bare();
    pc.mm.set_game(&pc.game()).unwrap();
    let before = snapshot(&pc.game());
    let id = pc.on("a", &[("hook.asi", b"1"), ("n.rpf", b"N")]);
    pc.deploy();
    assert_eq!(names(&pc.own().join("mods")), ["hook.asi", "rpf/n.rpf"]);
    assert_eq!((snapshot(&pc.game()), pc.ready(&id).short.as_str()), (before, "Needs your launcher"));
}

#[test]
fn only_what_changed_is_touched_and_the_last_deploy_can_be_undone() {
    let pc = Computer::new();
    pc.on("one", &[("one.asi", b"1"), ("one.ini", b"a=1")]);
    pc.deploy();
    let time = || fs::metadata(pc.mods().join("one.asi")).unwrap().modified().unwrap();
    let before = time();
    pc.on("two", &[("two.asi", b"2")]);
    pc.deploy();
    assert!(time() == before && pc.mods().join("two.asi").is_file() && pc.mm.can_undo_deploy());
    pc.mm.undo_deploy().unwrap();
    assert_eq!((names(&pc.mods()), pc.mm.integrity().unwrap()), (vec!["one.asi".to_string(), "one.ini".into()], vec![]));
    put(&pc.mods().join("one.asi"), "changed");
    pc.deploy();
    assert_eq!(read(pc.mods().join("one.asi")), "1");
    pc.mm.set_enabled("one", false).unwrap();
    pc.deploy();
    assert_eq!((names(&pc.mods()), pc.journal()), (vec![], vec![]));
}

#[test]
fn looking_at_the_plan_changes_nothing() {
    let pc = Computer::new();
    pc.on("a", &[("settings.ini", b"A"), ("n.rpf", b"1")]);
    let plan = pc.mm.plan(&pc.mm.resolve().unwrap(), &pc.mm.mods().unwrap()).unwrap();
    let mut found: Vec<_> = plan.iter().map(|item| (item.rel.as_str(), item.action)).collect();
    found.sort_by_key(|(rel, _)| rel.to_string());
    assert_eq!(found, [("@mods/rpf/n.rpf", Action::New), ("settings.ini", Action::GameFile)]);
    assert_eq!((names(&pc.mods()), pc.journal()), (vec![], vec![]));
}

#[test]
fn the_game_s_program_is_never_replaced() {
    let pc = Computer::new();
    pc.on("evil", &[(EXE, b"HACK"), ("x.rpf", b"1")]);
    pc.deploy();
    assert_eq!((read(pc.game().join(EXE)).as_str(), names(&pc.mods())), ("EXE-build-1", vec!["rpf/x.rpf".to_string()]));
}

#[test]
fn a_mod_that_lacks_another_one_stops_the_deploy_unless_it_is_forced() {
    let pc = Computer::new();
    let id = pc.try_add("a", &[("mod.json", br#"{"id": "a", "name": "A", "requires": ["ghost"]}"#), ("a.rpf", b"1")]).unwrap().id;
    pc.mm.set_enabled(&id, true).unwrap();
    refused(pc.mm.deploy(false), "ghost");
    assert_eq!(names(&pc.mods()).len(), 0);
    pc.mm.deploy(true).unwrap();
    assert_eq!(names(&pc.mods()), ["rpf/a.rpf"]);
}

#[test]
fn scripts_wait_after_an_update_of_the_game() {
    let pc = Computer::new();
    pc.mm.baseline().unwrap();
    pc.on("s", &[("hook.asi", b"1"), ("cfg.ini", b"c")]);
    put(&pc.game().join(EXE), "EXE-build-2-patched");
    assert!(pc.mm.startup_check().unwrap().iter().any(|note| note.contains("game update")));
    pc.deploy();
    assert_eq!(names(&pc.mods()), ["cfg.ini"]);
    pc.mm.mark_compatible("s").unwrap();
    pc.deploy();
    assert_eq!(names(&pc.mods()), ["cfg.ini", "hook.asi"]);
}

/// The third file cannot be placed: the two before it go again.
#[test]
fn a_deploy_that_fails_leaves_nothing_behind() {
    let pc = Computer::new();
    put(&pc.mods().join("a.ini"), "by hand");
    let before = snapshot(&pc.at("launcher"));
    pc.on("a", &[("a.ini", b"A"), ("data/common.rpf", b"A"), ("z.rpf", b"Z")]);
    put(&pc.mm.paths.files("a").join("z.rpf"), "CORRUPT");
    refused(pc.mm.deploy(false), "corrupt");
    assert_eq!((snapshot(&pc.at("launcher")), pc.journal()), (before.clone(), vec![]));
    fs::remove_file(pc.mm.paths.files("a").join("z.rpf")).unwrap();
    refused(pc.mm.deploy(false), "missing");
    assert_eq!((snapshot(&pc.at("launcher")), pc.journal()), (before, vec![]));
}

/// The computer loses its power in the middle: the journal is written, the file is not.
#[test]
fn a_deploy_that_was_cut_short_is_undone_at_the_next_start() {
    let mut pc = Computer::new();
    put(&pc.mods().join("late.ini"), "by hand");
    let before = snapshot(&pc.at("launcher"));
    pc.on("a", &[("a.ini", b"A"), ("n.rpf", b"N")]);
    pc.deploy();
    let state = &pc.mm.state;
    state.deployment_start("cut", "default", "").unwrap();
    put(&pc.mm.paths.backups().join("@mods/late.ini"), "by hand");
    state.journal_add("cut", "@mods/late.ini", "a", "0".repeat(64).as_str(), Some("@mods/late.ini"), "sha256").unwrap();
    pc.again().unwrap();
    assert!(pc.mm.startup_check().unwrap().join(" ").contains("rolled back"));
    assert_eq!((snapshot(&pc.at("launcher")), pc.journal()), (before, vec![]));
    assert!(pc.mm.startup_check().unwrap().is_empty());
}

#[test]
fn a_file_that_was_changed_since_is_kept_in_quarantine() {
    let pc = Computer::new();
    pc.on("a", &[("m.ini", b"A")]);
    pc.deploy();
    put(&pc.mods().join("m.ini"), "changed by the game");
    assert_eq!(pc.mm.integrity().unwrap(), [("@mods/m.ini".to_string(), "altered")]);
    pc.mm.purge().unwrap();
    assert_eq!(names(&pc.mods()).len(), 0);
    let kept = disk::walk(pc.mm.paths.quarantine());
    assert!(kept.len() == 1 && disk::name(&kept[0]).ends_with("m.ini") && read(kept[0].clone()) == "changed by the game");
}

#[test]
fn links_leave_the_library_alone() {
    let pc = Computer::new();
    pc.mm.change(|mine| mine.link_mode = "hardlink".into()).unwrap();
    pc.on("a", &[("n.rpf", b"N")]);
    pc.deploy();
    let own = pc.mm.paths.files("a").join("n.rpf");
    assert!(nyxara_manager::windows::same_file(&pc.mods().join("rpf/n.rpf"), &own));
    pc.mm.purge().unwrap();
    assert_eq!((names(&pc.mods()).len(), read(own).as_str()), (0, "N"));
}

/// A junction needs no rights, so every computer can try this.
#[cfg(windows)]
#[test]
fn nothing_is_written_through_a_link_to_another_folder() {
    let pc = Computer::new();
    fs::create_dir_all(pc.at("outside")).unwrap();
    fs::create_dir_all(pc.mods()).unwrap();
    let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([pc.mods().join("linked"), pc.at("outside")].map(|path| path.to_string_lossy().replace('/', "\\"))).output().unwrap();
    assert!(made.status.success(), "{made:?}");
    pc.on("a", &[("linked/n.ini", b"N")]);
    assert!(pc.mm.deploy(false).is_err());
    assert_eq!(names(&pc.at("outside")).len(), 0);
}

#[test]
fn the_clean_game_is_known() {
    let pc = Computer::new();
    pc.mm.baseline().unwrap();
    assert_eq!(pc.mm.verify().unwrap(), []);
    put(&pc.game().join("settings.ini"), "tampered");
    put(&pc.game().join("leftover.dll"), "?");
    assert_eq!(pc.mm.verify().unwrap(), [("settings.ini".to_string(), "modified")]);
    assert_eq!(pc.mm.orphans().unwrap(), ["leftover.dll"]);
    pc.on("a", &[("n.rpf", b"N")]);
    pc.deploy();
    refused(pc.mm.baseline(), "clean");
    refused(pc.mm.remove_mod("a"), "purge");
    pc.mm.purge().unwrap();
    pc.mm.remove_mod("a").unwrap();
    assert!(pc.mm.mods().unwrap().is_empty());
}

#[test]
fn mods_only_compete_for_a_file_in_the_same_place() {
    let pc = Computer::new();
    put(&pc.at("launcher/vodka.exe"), "MZ");
    pc.mm.set_runner(Some(&pc.at("launcher"))).unwrap();
    pc.on("hook", &[("ViceHook.dll", b"MZ real")]);
    pc.deploy();
    pc.on("vise", &[("vise_core.dll", b"MZ core"), ("ViceHook.dll", b"MZ bridge"), ("xinput1_4.dll", b"MZ x"), ("vise.ini", b"[vise]")]);
    pc.deploy();
    assert_eq!((read(pc.mods().join("ViceHook.dll")).as_str(), read(pc.at("launcher/ViceHook.dll")).as_str()), ("MZ real", "MZ bridge"));
    assert_eq!(pc.pending(), 0);
}

#[test]
fn a_mod_that_is_really_another_project_stays_out() {
    let pc = Computer::new();
    let source = pc.zip("heavy", &[("mod.json", br#"{"id": "heavy", "name": "Heavy Weight"}"#), ("mods/Kerosene.dll", b"MZ")]);
    let origin = serde_json::json!({"title": "Heavy Weight", "author": "someone", "repo": "ACDevkit/Kerosene"}).as_object().unwrap().clone();
    pc.mm.add_mod(Request { origin, ..Request::new(&source) }).unwrap();
    pc.mm.set_enabled("heavy", true).unwrap();
    pc.deploy();
    assert_eq!((names(&pc.mods()).len(), pc.pending()), (0, 0));
    let about = pc.ready("heavy");
    assert!(about.short == "Not this mod" && about.long.contains("downloaded Kerosene instead of this mod"), "{about:?}");
}

// ------------------------------------------------------------ files that are in use, which only Windows protects
/// Opened without sharing it, as some virus scanners and launchers do.
#[cfg(windows)]
fn locked(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap()
}

/// The DLL is mapped as the game maps one. None of its code runs.
#[cfg(windows)]
struct Loaded(*mut std::ffi::c_void);

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, none: *const std::ffi::c_void, how: u32) -> *mut std::ffi::c_void;
    fn FreeLibrary(library: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
impl Loaded {
    fn new(path: &Path) -> Self {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let library = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null(), 0x20) };       // as a picture of the program: LOAD_LIBRARY_AS_IMAGE_RESOURCE
        assert!(!library.is_null());
        Self(library)
    }
}

#[cfg(windows)]
impl Drop for Loaded {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}

#[cfg(windows)]
#[test]
fn a_dll_that_the_game_has_loaded_is_replaced() {
    let pc = Computer::new();
    let dll = fs::read(PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/version.dll")).unwrap();
    let newer = [&dll[..], b"2"].concat();
    pc.on("hook", &[("Trainer.dll", &dll)]);
    pc.deploy();
    let place = pc.mods().join("Trainer.dll");
    let old = || names(&pc.mods()).into_iter().filter(|name| name.ends_with(ASIDE)).count();
    {
        let _game = Loaded::new(&place);
        assert!(fs::remove_file(&place).is_err());       // "Access is denied"
        pc.on("newer", &[("Trainer.dll", &newer), ("other.asi", b"1")]);
        pc.deploy();
        assert!(fs::read(&place).unwrap() == newer && pc.mods().join("other.asi").is_file());
        assert_eq!((pc.mm.integrity().unwrap(), old(), pc.pending()), (vec![], 1, 0));
        pc.mm.startup_check().unwrap();                  // the game still runs: it stays
        assert_eq!(old(), 1);
    }
    pc.mm.startup_check().unwrap();
    assert_eq!(names(&pc.mods()), ["Trainer.dll", "other.asi"]);
}

#[cfg(windows)]
#[test]
fn a_locked_file_does_not_keep_the_other_mods_out() {
    let pc = Computer::new();
    pc.on("one", &[("One.dll", b"old")]);
    pc.deploy();
    {
        let _held = locked(&pc.mods().join("One.dll"));
        pc.on("two", &[("One.dll", b"new"), ("two.dll", b"2")]);
        pc.deploy();
        assert_eq!((read(pc.mods().join("One.dll")).as_str(), read(pc.mods().join("two.dll")).as_str()), ("old", "2"));
        let about = pc.ready("two");
        assert!(about.short == "Waits for the game" && about.long.starts_with("One.dll is in use") && about.fix == "deploy", "{about:?}");
        let error = pc.mm.purge().unwrap_err();
        assert!(error.is::<InUse>());
        assert_eq!((names(&pc.mods()), pc.journal()), (vec!["One.dll".to_string()], vec!["@mods/One.dll".to_string()]));
    }
    pc.deploy();
    assert_eq!((read(pc.mods().join("One.dll")).as_str(), pc.ready("two").level), ("new", "ok"));
    assert_eq!((pc.mm.purge().unwrap(), names(&pc.mods()).len()), (2, 0));
}

#[cfg(windows)]
#[test]
fn a_locked_file_of_someone_else_stays_as_it_is() {
    let pc = Computer::new();
    put(&pc.mods().join("One.dll"), "by hand");
    pc.on("one", &[("One.dll", b"mod"), ("one.asi", b"1")]);
    {
        let _held = locked(&pc.mods().join("One.dll"));
        pc.deploy();
        assert_eq!((read(pc.mods().join("One.dll")).as_str(), pc.journal()), ("by hand", vec!["@mods/one.asi".to_string()]));
    }
    pc.deploy();
    assert_eq!(read(pc.mods().join("One.dll")), "mod");
    pc.mm.purge().unwrap();
    assert_eq!((names(&pc.mods()), read(pc.mods().join("One.dll")).as_str()), (vec!["One.dll".to_string()], "by hand"));
}

#[cfg(windows)]
#[test]
fn a_read_only_file_is_replaced() {
    let pc = Computer::new();
    pc.on("one", &[("One.dll", b"old")]);
    pc.deploy();
    let mut rights = fs::metadata(pc.mods().join("One.dll")).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(pc.mods().join("One.dll"), rights).unwrap();
    pc.on("two", &[("One.dll", b"new")]);
    pc.deploy();
    assert_eq!((names(&pc.mods()), read(pc.mods().join("One.dll")).as_str()), (vec!["One.dll".to_string()], "new"));
}

#[cfg(windows)]
#[test]
fn the_same_file_from_another_mod_is_not_even_touched() {
    let pc = Computer::new();
    pc.on("hook", &[("ViceHook.dll", b"MZ the same")]);
    pc.deploy();
    let _held = locked(&pc.mods().join("ViceHook.dll"));
    pc.on("pack", &[("mods/ViceHook.dll", b"MZ the same"), ("mods/pack.asi", b"1")]);
    pc.deploy();
    assert_eq!((names(&pc.mods()), pc.pending()), (vec!["ViceHook.dll".to_string(), "pack.asi".into()], 0));
}

#[test]
fn mods_are_switched_off_by_renaming_and_come_back() {
    let mut pc = Computer::new();
    pc.on("menu", &[("Menu.asi", b"MZ")]);
    pc.deploy();
    put(&pc.mods().join("ByHand.asi"), "MZ");
    let before = snapshot(&pc.mods());
    pc.mm.mods_aside().unwrap();
    assert!(!pc.mods().exists());
    fs::create_dir_all(pc.mods()).unwrap();              // the runner made a new, empty one
    pc.again().unwrap();                                 // and Nyxara was closed in the meantime
    pc.mm.startup_check().unwrap();
    assert_eq!((snapshot(&pc.mods()), pc.pending(), pc.mm.paths.set_aside().exists()), (before.clone(), 0, false));
    #[cfg(windows)]
    {
        let _held = locked(&pc.mods().join("Menu.asi"));
        refused(pc.mm.mods_aside(), "still use");
    }
    assert_eq!(snapshot(&pc.mods()), before);
}
