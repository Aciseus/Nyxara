//! The list of mods is what lies in the mods folder, also when files are put there or taken out by hand.

use nyxara_manager::tests::*;

/// The smallest file that counts as a plugin, with a version in it.
fn plugin(version: Option<[u16; 4]>) -> Vec<u8> {
    let mut data = vec![0u8; 0x400];
    data[..2].copy_from_slice(b"MZ");
    data[0x3C] = 0x80;
    data[0x80..0x86].copy_from_slice(b"PE\0\0\x64\x86");
    data[0x86] = 1;                                      // one section
    data[0x94] = 0xF0;
    data[0x96] = 0x22;                                   // a program
    data[0x97] = 0x20;                                   // that is a DLL
    data[0x98..0x9A].copy_from_slice(&[0x0B, 2]);
    if let Some([a, b, c, d]) = version {
        data.extend("VS_VERSION_INFO".encode_utf16().flat_map(u16::to_le_bytes));
        data.extend([0; 4]);
        data.extend(0xFEEF_04BDu32.to_le_bytes());
        data.extend([0; 4]);
        for number in [b, a, d, c] { data.extend(number.to_le_bytes()); }
        data.extend([0; 40]);
    }
    data
}

fn listed(pc: &Computer) -> Vec<String> {
    let mut all: Vec<String> = pc.mm.mods().unwrap().into_values().map(|one| one.name).collect();
    all.sort();
    all
}

#[test]
fn what_lies_in_the_mods_folder_is_in_the_list() {
    let pc = Computer::new();
    let mods = pc.mods();
    put(&mods.join("BrutalFistfightsVI.asi"), plugin(Some([1, 4, 2, 0])));
    put(&mods.join("BrutalFistfightsVI.ini"), "a=1");
    put(&mods.join("scripts/garage/main.lua"), "print(1)");
    put(&mods.join("notes.txt"), "mine");
    let times = || disk::walk(&mods).iter().map(|path| fs::metadata(path).unwrap().modified().unwrap()).collect::<Vec<_>>();
    let before = times();
    let mut new = pc.mm.sync_mods_folder().unwrap().new;
    new.sort();
    assert_eq!((new, listed(&pc)), (vec!["BrutalFistfightsVI".to_string(), "garage".into()], vec!["BrutalFistfightsVI".to_string(), "garage".into()]));
    let one = pc.mm.get_mod("brutalfistfightsvi").unwrap();
    assert_eq!((one.version.as_str(), one.files.len(), pc.pending()), ("1.4.2", 2, 0));
    assert!(pc.mm.active_profile().unwrap().mods.iter().all(|entry| entry.enabled) && !pc.mm.sync_mods_folder().unwrap().changed);
    pc.deploy();
    assert_eq!(times(), before, "nothing was touched");
    pc.mm.set_enabled("brutalfistfightsvi", false).unwrap();
    pc.deploy();
    assert!(!mods.join("BrutalFistfightsVI.asi").exists() && !pc.mm.sync_mods_folder().unwrap().changed);
    pc.mm.set_enabled("brutalfistfightsvi", true).unwrap();
    pc.deploy();
    assert_eq!(fs::read(mods.join("BrutalFistfightsVI.asi")).unwrap(), plugin(Some([1, 4, 2, 0])));
}

#[test]
fn vicehook_is_one_mod_and_libraries_are_none() {
    let pc = Computer::new();
    put(&pc.mods().join("ViceHook.dll"), plugin(Some([0, 9, 2, 0])));
    put(&pc.mods().join("ViceMenu.asi"), plugin(None));
    for name in ["ggml-base.dll", "llama.dll", "onnxruntime.dll"] { put(&pc.mods().join(name), plugin(None)); }
    pc.mm.sync_mods_folder().unwrap();
    let one = pc.mm.get_mod("vicehook").unwrap();
    assert_eq!((listed(&pc), one.files.len(), one.version.as_str(), one.category.as_str()), (vec!["ViceHook".to_string()], 2, "0.9.2", "Tools"));
    assert!(pc.mods().join("llama.dll").is_file());
}

#[test]
fn files_that_are_replaced_or_taken_out_by_hand_are_noticed() {
    let pc = Computer::new();
    put(&pc.mods().join("One.asi"), plugin(Some([1, 4, 2, 0])));
    put(&pc.mods().join("Two.asi"), plugin(None));
    pc.mm.sync_mods_folder().unwrap();
    pc.on("mine", &[("Mine.asi", &plugin(None)[..])]);
    pc.deploy();
    put(&pc.mods().join("One.asi"), plugin(Some([2, 0, 0, 0])));
    fs::remove_file(pc.mods().join("Two.asi")).unwrap();
    fs::remove_file(pc.mods().join("Mine.asi")).unwrap();
    assert_eq!(pc.mm.sync_mods_folder().unwrap().gone, ["Two"]);
    assert_eq!(listed(&pc), ["One", "mine"], "what Nyxara installed is not forgotten");
    assert_eq!((pc.mm.get_mod("one").unwrap().version.as_str(), pc.pending()), ("2.0", 0));
    assert_eq!(pc.mm.integrity().unwrap(), [("@mods/Mine.asi".to_string(), "missing")]);
    assert!(disk::walk(pc.mm.paths.quarantine()).iter().any(|path| disk::name(path) == "Two.asi"), "a copy is kept");
}

#[test]
fn another_mods_folder_has_its_own_mods() {
    let pc = Computer::new();
    put(&pc.mods().join("One.asi"), plugin(None));
    pc.mm.sync_mods_folder().unwrap();
    assert_eq!(listed(&pc), ["One"]);
    fs::create_dir_all(pc.at("second")).unwrap();
    pc.mm.set_mods_folder(Some(&pc.at("second/mods"))).unwrap();
    assert!(pc.mods().join("One.asi").is_file(), "what was put there by hand stays there");
    pc.mm.sync_mods_folder().unwrap();
    assert_eq!(listed(&pc).len(), 0);
    pc.mm.set_mods_folder(Some(&pc.mods())).unwrap();
    pc.mm.sync_mods_folder().unwrap();
    assert_eq!(listed(&pc), ["One"]);
}

#[test]
fn a_running_program_says_where_its_file_is() {
    let mine = std::env::current_exe().unwrap();
    assert!(nyxara_manager::windows::program_of(std::process::id()).is_some_and(|program| nyxara_manager::windows::same_file(&program, &mine)));
    assert_eq!(nyxara_manager::windows::program_of(u32::MAX), None);
}
