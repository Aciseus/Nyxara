//! Downloads are unpacked, checked and put into the library. Nothing in them can reach a place outside of it.

use nyxara_manager::downloads::{file_name, save, Asset, Cancelled, Watch};
use nyxara_manager::ingestion::{ArchivePackage, NeedsChoice};
use nyxara_manager::tests::*;
use nyxara_manager::trust::{assess_file, imports, HashRegistry, Verdict};
use nyxara_manager::util::sha256_file;
use serde_json::json;
use sha2::{Digest, Sha256};

fn files(one: &Mod) -> Vec<&str> {
    let mut all: Vec<&str> = one.files.keys().map(String::as_str).collect();
    all.sort();
    all
}

#[test]
fn a_folder_around_everything_is_taken_off() {
    let pc = Computer::new();
    let one = pc.try_add("m", &[("CoolMod/mod.json", br#"{"id": "cool-mod", "name": "Cool", "version": "2.1", "author": "me"}"#), ("CoolMod/data/new.rpf", b"x"), ("CoolMod/settings.ini", b"a")]).unwrap();
    assert_eq!((one.id.as_str(), one.version.as_str(), one.inferred, files(&one)), ("cool-mod", "2.1", false, vec!["data/new.rpf", "settings.ini"]));
    assert!(pc.mm.paths.files("cool-mod").join("data/new.rpf").is_file());
    // but a folder that the game has as well stays
    assert_eq!(files(&pc.try_add("only-data", &[("data/x.rpf", b"1")]).unwrap()), ["data/x.rpf"]);
    assert_eq!(files(&pc.try_add("wrapped", &[("Some Mod 1.0/data/y.rpf", b"1")]).unwrap()), ["data/y.rpf"]);
}

#[test]
fn a_mod_without_a_manifest_is_understood_by_its_files() {
    let pc = Computer::new();
    let one = pc.try_add("raw-mod", &[("hook.asi", b"1"), ("data/x.rpf", b"2"), ("cfg.ini", b"3"), ("readme.txt", b"docs"), ("preview.png", b"png")]).unwrap();
    assert!(one.inferred && one.has_scripts && one.id == "raw-mod" && one.thumbnail.as_deref() == Some("preview.png"));
    let mut kinds: Vec<(&str, &str)> = one.files.iter().map(|(rel, file)| (rel.as_str(), file.kind.as_str())).collect();
    kinds.sort();
    assert_eq!(kinds, [("cfg.ini", "config"), ("data/x.rpf", "archive"), ("hook.asi", "script")]);
    let mut docs = one.docs.clone();
    docs.sort();
    assert_eq!(docs, ["preview.png", "readme.txt"]);
}

#[test]
fn a_manifest_says_where_files_go() {
    let pc = Computer::new();
    let rules = pc.try_add("r", &[("mod.json", br#"{"name": "Rules", "install": [{"from": "content", "to": "mods"}]}"#), ("content/a.rpf", b"1"), ("content/sub/b.rpf", b"2"), ("notes/x.txt", b"n")]).unwrap();
    assert_eq!(files(&rules), ["mods/a.rpf", "mods/sub/b.rpf"]);
    let one = pc.try_add("t", &[("mod.json", br#"{"name": "T", "target_dir": "mods/t"}"#), ("a.rpf", b"1")]).unwrap();
    assert_eq!(files(&one), ["mods/t/a.rpf"]);
    refused(pc.try_add("bad", &[("mod.json", br#"{"id": "Bad ID!", "name": "x"}"#), ("a.rpf", b"1")]), "mod.json invalid");
}

#[test]
fn a_runner_of_the_community_has_folders_of_its_own() {
    let pc = Computer::new();
    let mut about = json!({"id": "community", "name": "Community Runner", "executable": EXE, "plugin_dir": "plugins", "script_dir": "scripts", "archive_dir": "mods"});
    put(&pc.mm.paths.adapters().join("community.json"), about.to_string());
    pc.mm.set_adapter("community").unwrap();
    let one = pc.try_add("runner-mod", &[("hook.asi", b"asi"), ("native.dll", b"dll"), ("hotfix.lua", b"lua"), ("data/world.rpf", b"rpf")]).unwrap();
    assert_eq!(files(&one), ["mods/data/world.rpf", "plugins/hook.asi", "plugins/native.dll", "scripts/hotfix.lua"]);
    about["plugin_dir"] = json!("../outside");
    put(&pc.mm.paths.adapters().join("community.json"), about.to_string());
    assert!(pc.mm.set_adapter("community").is_err() || pc.mm.adapters.get("community").is_err());
}

#[test]
fn a_file_cannot_leave_the_library() {
    let pc = Computer::new();
    for evil in ["../../evil.txt", "/abs/evil.txt", "C:/evil.txt", "a/../../b", "con.txt", "file.txt:stream", r"..\..\evil.txt"] {
        let before = names(&pc.at("data/mods"));
        assert!(pc.try_add("evil", &[(evil, b"x")]).is_err(), "{evil}");
        assert!(names(&pc.at("data/mods")) == before && !pc.at("evil.txt").exists() && !pc.at("data/evil.txt").exists(), "{evil}");
    }
    let path = pc.at("link.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    zip.add_symlink("link", "/etc/passwd", zip::write::SimpleFileOptions::default()).unwrap();
    zip.finish().unwrap();
    refused(pc.mm.add_mod(Request::new(&path)), "link");
}

#[test]
fn what_cannot_be_installed_says_why() {
    let pc = Computer::new();
    put(&pc.at("x.txt"), "hi");
    refused(pc.mm.add_mod(Request::new(&pc.at("x.txt"))), "nsupported");
    refused(pc.try_add("docs", &[("readme.txt", b"only docs")]), "Nothing installable");
    assert!(pc.try_add("package", &[("levels.rpf/a.zdr", b"1")]).unwrap_err().is::<ArchivePackage>());
    pc.mm.change(|mine| mine.max_extract_gb = 0.000001).unwrap();        // about 1 KB
    refused(pc.try_add("big", &[("a.rpf", &[b'x'; 5000])]), "size limit");
}

#[test]
fn a_mod_with_several_versions_asks_which_one() {
    let pc = Computer::new();
    let both: [(&str, &[u8]); 2] = [("Low/car.rpf", b"low"), ("High/car.rpf", b"high")];
    let error = pc.try_add("car", &both).unwrap_err();
    let choice = error.downcast_ref::<NeedsChoice>().unwrap_or_else(|| panic!("{error}"));
    assert_eq!(choice.options.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), ["High", "Low"].into());
    let source = pc.zip("car", &both);
    let one = pc.mm.add_mod(Request { choice: Some(vec!["High".into()]), ..Request::new(&source) }).unwrap();
    assert_eq!((files(&one), read(pc.mm.paths.files(&one.id).join("car.rpf")).as_str()), (vec!["car.rpf"], "high"));
}

#[test]
fn archives_are_known_by_what_is_in_them() {
    let pc = Computer::new();
    let zip = pc.zip("disguised", &[("a.rpf", b"1")]);
    fs::rename(&zip, pc.at("disguised.rar")).unwrap();
    assert_eq!(files(&pc.mm.add_mod(Request::new(&pc.at("disguised.rar"))).unwrap()), ["a.rpf"]);
    put(&pc.at("src/Wrapper/data/s.rpf"), "7z");
    sevenz_rust2::compress_to_path(pc.at("src"), pc.at("m.7z")).unwrap();
    assert_eq!(files(&pc.mm.add_mod(Request::new(&pc.at("m.7z"))).unwrap()), ["data/s.rpf"]);
}

#[test]
fn a_folder_can_be_installed_and_updated() {
    let pc = Computer::new();
    let folder = pc.at("foldermod");
    put(&folder.join("data/z.rpf"), "1");
    put(&folder.join("mod.json"), manifest("fm", "1"));
    pc.mm.add_mod(Request::new(&folder)).unwrap();
    pc.mm.edit_mod("fm", |one| one.compatible_builds = vec!["abc".into()]).unwrap();
    put(&folder.join("mod.json"), manifest("fm", "2"));
    let one = pc.mm.add_mod(Request::new(&folder)).unwrap();
    assert_eq!((one.version.as_str(), one.compatible_builds, pc.mm.mods().unwrap().len()), ("2", vec!["abc".to_string()], 1));
}

#[test]
fn an_update_keeps_the_settings_and_can_be_undone() {
    let pc = Computer::new();
    let first = manifest("m", "1.0");
    pc.try_add("a", &[("mod.json", first.as_bytes()), ("m.ini", b"[S]\nfov=60\nhud=1\n"), ("old.rpf", b"1")]).unwrap();
    pc.mm.set_enabled("m", true).unwrap();
    put(&pc.mm.begin_config_edit("m", "m.ini").unwrap(), "[S]\nfov=90\nhud=1\n");
    pc.deploy();
    // the new version has another name, drops a file and changes another setting
    let source = pc.zip("b", &[("mod.json", manifest("renamed", "2.0").as_bytes()), ("m.ini", b"[S]\nfov=60\nhud=2\n"), ("new.rpf", b"2")]);
    let one = pc.mm.add_mod(Request { keep_id: "m", ..Request::new(&source) }).unwrap();
    assert_eq!((one.id.as_str(), pc.mm.mods().unwrap().len()), ("m", 1));
    pc.deploy();
    assert_eq!(read(pc.mods().join("m.ini")).trim_end(), "[S]\nfov=90\nhud=2");
    assert_eq!(names(&pc.mods()), ["m.ini", "rpf/new.rpf"]);
    pc.mm.go_back("m").unwrap();
    pc.deploy();
    assert_eq!((pc.mm.get_mod("m").unwrap().version.as_str(), read(pc.mods().join("m.ini")).as_str()), ("1.0", "[S]\nfov=90\nhud=1\n"));
    assert_eq!(names(&pc.mods()), ["m.ini", "rpf/old.rpf"]);
    pc.mm.go_back("m").unwrap();
    assert_eq!(pc.mm.get_mod("m").unwrap().version, "2.0");
    pc.mm.purge().unwrap();
    pc.mm.remove_mod("m").unwrap();
    assert!(!pc.mm.paths.previous().join("m").exists());
}

#[test]
fn the_page_of_a_mod_fills_in_what_it_does_not_say() {
    let pc = Computer::new();
    put(&pc.at("pic"), b"\x89PNG....");
    let origin = json!({"title": "Kerosene: Mod Menu & Trainer", "version": "1.2", "author": "Ashton", "summary": "A menu.", "url": "https://gta6-mods.io/mods/kerosene"}).as_object().unwrap().clone();
    let source = pc.zip("download_812", &[("k.asi", b"MZ")]);
    let one = pc.mm.add_mod(Request { origin, cover: Some(pc.at("pic")), ..Request::new(&source) }).unwrap();
    assert_eq!((one.name.as_str(), one.version.as_str(), one.author.as_str()), ("Kerosene: Mod Menu & Trainer", "1.2", "Ashton"));
    assert!(pc.mm.paths.staging().join(&one.id).join("docs").join(one.thumbnail.unwrap()).is_file());
    assert_eq!(one.origin["url"], "https://gta6-mods.io/mods/kerosene");
}

#[test]
fn a_mod_of_one_s_own_can_be_shared() {
    let pc = Computer::new();
    put(&pc.at("x/hook.asi"), "MZ");
    let one = pc.mm.create_mod("My Mod", &[pc.at("x/hook.asi")], "me", "It does things.").unwrap();
    pc.mm.export_mod(&one.id, &pc.at("shared.zip")).unwrap();
    pc.mm.remove_mod(&one.id).unwrap();
    let again = pc.mm.add_mod(Request::new(&pc.at("shared.zip"))).unwrap();
    assert_eq!((again.name.as_str(), again.author.as_str(), again.description.as_str(), files(&again)), ("My Mod", "me", "It does things.", files(&one)));
}

// ------------------------------------------------------------ downloads
#[test]
fn a_download_is_checked_before_it_counts() {
    let pc = Computer::bare();
    let (data, folder) = ([&b"PK"[..], &[b'x'; 500_000]].concat(), pc.at("downloads"));
    let digest = format!("sha256:{}", Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect::<String>());
    let file = Asset { name: "mod.zip".into(), size: data.len() as u64, digest, ..Default::default() };
    let seen = RefCell::new((0, 0));
    let watch = Watch { progress: &|done, all, _| *seen.borrow_mut() = (done, all), stopped: &|| false, limit: &|| 0.0 };
    let path = save(&data[..], &file, file.size, &folder, &watch).unwrap();
    assert!(fs::read(&path).unwrap() == data && *seen.borrow() == (file.size, file.size));
    fs::remove_file(path).unwrap();
    refused(save(&data[..], &Asset { digest: format!("sha256:{}", "0".repeat(64)), ..file.clone() }, file.size, &folder, &watch), "does not match");
    refused(save(&data[..9], &file, file.size, &folder, &watch), "stopped early");
    assert!(save(&data[..], &file, file.size, &folder, &Watch { stopped: &|| true, ..watch }).unwrap_err().is::<Cancelled>());
    assert_eq!(names(&folder).len(), 0);
    for address in ["https://github.com.evil.example/x", "http://github.com/x", "file:///C:/x", "https://evil.example/github.com"] {
        assert!(nyxara_manager::downloads::fetch(&Asset { url: address.into(), ..file.clone() }, &folder, &Watch { progress: &|_, _, _| (), stopped: &|| false, limit: &|| 0.0 }).is_err(), "{address}");
    }
    assert!(!file_name("../../a.zip").contains('/') && file_name("...") == "mod.zip");
}

// ------------------------------------------------------------ what a file could do
/// A program that asks for one function of ws2_32.dll.
fn program_with_network() -> Vec<u8> {
    let mut data = vec![0u8; 0x800];
    let mut write = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
    let number = |value: u32| value.to_le_bytes();
    write(0, b"MZ");
    write(0x3C, &number(0x80));
    write(0x80, b"PE\0\0");
    write(0x86, &[1, 0]);
    write(0x94, &[0xE0, 0]);
    write(0x98, &[0x0B, 1]);
    write(0x98 + 60, &number(0x200));
    write(0x98 + 104, &[number(0x1000), number(40)].concat());
    write(0x98 + 0xE0 + 8, &[number(0x200), number(0x1000), number(0x200), number(0x200)].concat());
    write(0x200, &[number(0x1040), number(0), number(0), number(0x1030), number(0x1040)].concat());
    write(0x230, b"ws2_32.dll\0");
    write(0x240, &number(0x1060));
    write(0x260, b"\0\0WSAStartup\0");
    data
}

#[test]
fn programs_that_use_the_network_are_named_and_known_ones_count() {
    let pc = Computer::bare();
    let (path, list) = (pc.at("sample.asi"), pc.at("known.json"));
    put(&path, program_with_network());
    assert!(imports(&path).unwrap().contains("ws2_32.dll"));
    let judge = |path: &Path| assess_file(path, None, &HashRegistry::open(&list).unwrap()).unwrap();
    assert_eq!(judge(&path).badge, "Network Access");
    put(&path, "MZ another one");
    assert_eq!(judge(&path).badge, "Unverified Binary");
    let digest = sha256_file(&path).unwrap();
    put(&list, json!({"trusted": {&digest: "Reviewed release"}, "blocked": {}}).to_string());
    assert_eq!(judge(&path).badge, "Verified");
    put(&list, json!({"trusted": {}, "blocked": {&digest: "Tampered"}}).to_string());
    assert_eq!(judge(&path), Verdict::new("Blocked", "Tampered"));
}
