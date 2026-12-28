//! Which mod wins, what a mod needs, and files that several mods were put together in.

use indexmap::IndexMap;
use nyxara_manager::config::{Build, Settings};
use nyxara_manager::manifest::{satisfies, Manifest};
use nyxara_manager::merger::{merge_files, MergeError};
use nyxara_manager::profiles::Entry;
use nyxara_manager::records::{Dependency, ModFile};
use nyxara_manager::resolver::{auto_sort, resolve, Resolution};
use nyxara_manager::tests::*;
use serde_json::json;

fn one(id: &str, files: &[(&str, &str)]) -> Mod {
    let files = files.iter().map(|(rel, kind)| (rel.to_string(), ModFile { kind: kind.to_string(), sha: "x".into(), size: 1, ..Default::default() })).collect();
    Mod { id: id.into(), name: id.into(), version: "1.0".into(), files, ..Default::default() }
}

fn needs(id: &str, version: &str) -> Vec<Dependency> {
    vec![Dependency { id: id.into(), version: version.into() }]
}

fn all(mods: &[Mod]) -> IndexMap<String, Mod> {
    mods.iter().map(|one| (one.id.clone(), one.clone())).collect()
}

/// `order`: the mods in load order; one with a minus is off.
fn entries(order: &str) -> Vec<Entry> {
    order.split(' ').map(|id| Entry { id: id.trim_start_matches('-').into(), enabled: !id.starts_with('-') }).collect()
}

fn run(mods: &[Mod], order: &str) -> Resolution {
    resolve(&all(mods), &entries(order), &Settings::default(), &Build::default(), |_| None)
}

fn codes<'a>(issues: impl Iterator<Item = &'a nyxara_manager::resolver::Issue>) -> Vec<&'static str> {
    issues.map(|issue| issue.code).collect()
}

#[test]
fn versions_are_compared_by_their_numbers() {
    for (version, wanted, fits) in [("1.5", ">=1.0,<2", true), ("2.0", ">=1.0,<2", false), ("1.2.0", "1.2", true), ("3", "*", true), ("3", "", true), ("1.0", "!=1.0", false), ("1.10", ">1.9", true)] {
        assert_eq!(satisfies(version, wanted).unwrap(), fits, "{version} {wanted}");
    }
    assert!(Manifest::read(&json!({"name": "x", "requires": [{"id": "y", "version": ""}, 5]}), "x").is_err());
}

#[test]
fn the_last_mod_wins_whatever_its_capitals() {
    let mods = [one("a", &[("Data/X.rpf", "archive"), ("readme.txt", "doc")]), one("b", &[("data/x.rpf", "archive"), ("readme.txt", "doc")]), one("c", &[("data/x.rpf", "archive")])];
    let found = run(&mods, "a b -c");
    assert_eq!((found.winners["data/x.rpf"].as_str(), found.conflicts["data/x.rpf"].as_slice()), ("b", ["a".to_string(), "b".into()].as_slice()));
    assert!(found.issues.iter().any(|issue| issue.code == "file-conflict" && issue.id == "a") && !found.conflicts.contains_key("readme.txt"));
    assert_eq!(run(&mods, "c b a").winners["data/x.rpf"], "a");
}

#[test]
fn what_a_mod_needs_has_to_be_there_on_and_before_it() {
    let app = Mod { requires: needs("lib", ">=2"), ..one("app", &[("app.rpf", "archive")]) };
    let lib = |version: &str| Mod { version: version.into(), ..one("lib", &[("lib.rpf", "archive")]) };
    assert_eq!(codes(run(&[lib("1.0"), app.clone()], "lib app").errors()), ["dep-version"]);
    assert_eq!(codes(run(&[lib("2.1"), app.clone()], "lib app").errors()).len(), 0);
    assert_eq!(codes(run(&[lib("2.1"), app.clone()], "app lib").warnings()), ["dep-order"]);
    assert_eq!(codes(run(&[lib("2.1"), app.clone()], "-lib app").errors()), ["dep-disabled"]);
    assert_eq!(codes(run(&[app], "app").errors()), ["dep-missing"]);
    let enemies = [Mod { conflicts: vec!["b".into()], ..one("a", &[]) }, Mod { conflicts: vec!["a".into()], ..one("b", &[]) }];
    assert_eq!(codes(run(&enemies, "a b").errors()), ["declared-conflict"], "said once, not twice");
}

#[test]
fn a_loader_is_there_missing_or_unknown() {
    let mods = all(&[Mod { loader: Some("ldr".into()), ..one("a", &[]) }]);
    let with = |there: Option<bool>| {
        let found = resolve(&mods, &entries("a"), &Settings::default(), &Build::default(), |_| there);
        (codes(found.errors()), codes(found.warnings()))
    };
    assert_eq!([None, Some(false), Some(true)].map(with), [(vec![], vec!["loader-unknown"]), (vec!["loader-missing"], vec![]), (vec![], vec![])]);
}

#[test]
fn scripts_are_held_back_when_the_game_is_another_build() {
    let mut mine = Settings { build_hash: "old".into(), ..Default::default() };
    let now = Build { hash: "new".into(), version: "2".into(), ..Default::default() };
    let held = |script: Mod, mine: &Settings| !resolve(&all(&[script, one("d", &[("d.rpf", "archive")])]), &entries("s d"), mine, &now, |_| None).blocked_scripts.is_empty();
    let script = Mod { has_scripts: true, ..one("s", &[("h.asi", "script")]) };
    assert!(held(script.clone(), &mine));
    assert!(!held(Mod { compatible_builds: vec!["new".into()], ..script.clone() }, &mine));
    assert!(!held(Mod { game_builds: vec!["2".into()], ..script.clone() }, &mine));
    mine.hold_back_scripts_on_update = false;
    assert!(!held(script, &mine));
}

#[test]
fn sorting_puts_what_is_needed_first_and_moves_nothing_else() {
    let mods = all(&[Mod { requires: needs("c", ""), ..one("a", &[]) }, one("b", &[]), one("c", &[]), Mod { requires: needs("a", ""), ..one("d", &[]) }]);
    let sorted: Vec<String> = auto_sort(&mods, &entries("d a b c")).unwrap().into_iter().map(|entry| entry.id).collect();
    assert_eq!(sorted, ["b", "c", "a", "d"]);
    let ring = all(&[Mod { requires: needs("b", ""), ..one("a", &[]) }, Mod { requires: needs("a", ""), ..one("b", &[]) }]);
    refused(auto_sort(&ring, &entries("a b")), "cycle");
}

// ------------------------------------------------------------ files that several mods change
const BASE: &str = "<CVehicles><residentTxd>shared</residentTxd><InitDatas>\n<Item><modelName>taxi</modelName><speed value=\"10\"/></Item></InitDatas></CVehicles>";

fn car(name: &str, speed: u32) -> String {
    format!("<Item><modelName>{name}</modelName><speed value=\"{speed}\"/></Item>")
}

/// The file of the game with more cars, and another speed for its taxi.
fn with(cars: &str, taxi: u32) -> String {
    BASE.replace("</InitDatas>", &format!("{cars}</InitDatas>")).replace("value=\"10\"", &format!("value=\"{taxi}\""))
}

fn merged(rel: &str, first: &str, second: &str, base: Option<&str>) -> (String, Vec<String>) {
    let out = merge_files(rel, &[("A", first.as_bytes()), ("B", second.as_bytes())], base.map(str::as_bytes)).unwrap();
    (String::from_utf8(out.data).unwrap(), out.clashes)
}

#[test]
fn cars_of_both_mods_are_kept() {
    let (text, clashes) = merged("vehicles.meta", &with(&car("cheetah", 20), 10), &with(&car("banshee", 20), 10), Some(BASE));
    assert!(["taxi", "cheetah", "banshee"].iter().all(|name| text.matches(&format!("<modelName>{name}")).count() == 1) && clashes.is_empty(), "{text}");
    let only = |name: &str| format!("<C><InitDatas><Item><modelName>{name}</modelName></Item></InitDatas></C>");
    let (text, clashes) = merged("v.meta", &only("cheetah"), &only("banshee"), None);
    assert!(text.contains("cheetah") && text.contains("banshee") && clashes.is_empty());
}

#[test]
fn a_copy_that_was_not_changed_undoes_nothing() {
    let (text, clashes) = merged("v.meta", &with("", 99), &with(&car("banshee", 20), 10), Some(BASE));
    assert!(text.contains("value=\"99\"") && text.contains("banshee") && clashes.is_empty());
}

#[test]
fn a_value_that_both_change_is_named_and_the_later_mod_wins() {
    let (text, clashes) = merged("v.meta", &with("", 50), &with("", 60), Some(BASE));
    assert!(text.contains("value=\"60\"") && !text.contains("value=\"50\""));
    assert_eq!(clashes, ["CVehicles/InitDatas/Item/speed@value"]);
}

#[test]
fn what_one_mod_takes_out_stays_out_unless_the_other_changed_it() {
    let empty = BASE.replace(&car("taxi", 10), "");
    assert!(!merged("v.meta", &empty, &with(&car("x", 20), 10), Some(BASE)).0.contains("taxi"));
    let (text, clashes) = merged("v.meta", &empty, &with(&car("x", 20), 77), Some(BASE));
    assert!(text.contains("value=\"77\"") && !clashes.is_empty());
}

#[test]
fn settings_files_are_put_together_line_by_line() {
    let (text, clashes) = merged("s.ini", "top=1\n[Video]\nfps=60\nhdr=0\n", "top=1\n[Video]\nfps=30\nhdr=1\n[New]\nx=y\n", Some("top=1\n[Video]\nfps=30\nhdr=0\n"));
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!((lines, clashes.len()), (vec!["top=1", "[Video]", "fps=60", "hdr=1", "[New]", "x=y"], 0));
}

#[test]
fn damaged_or_dangerous_xml_is_refused() {
    for data in ["<a><b></a>", "<!DOCTYPE a [<!ENTITY x 'y'>]><a>&x;</a>"] {
        assert!(merge_files("v.meta", &[("A", b"<a/>"), ("B", data.as_bytes())], None).unwrap_err().is::<MergeError>(), "{data}");
    }
}

#[test]
fn a_combined_file_is_installed_and_taken_out() {
    let pc = Computer::new();
    pc.on("a", &[("v.meta", with(&car("cheetah", 20), 10).as_bytes())]);
    pc.on("b", &[("v.meta", with(&car("banshee", 20), 10).as_bytes())]);
    pc.deploy();
    assert!(!read(pc.mods().join("v.meta")).contains("cheetah"));
    pc.mm.set_merge("v.meta", true).unwrap();
    assert_eq!(pc.pending(), 1);
    pc.deploy();
    let text = read(pc.mods().join("v.meta"));
    assert!(text.contains("cheetah") && text.contains("banshee") && pc.pending() == 0 && pc.mm.integrity().unwrap().is_empty());
    pc.mm.purge().unwrap();
    assert!(!pc.mods().join("v.meta").exists() && !pc.game().join("v.meta").exists());
    put(&pc.mm.paths.files("a").join("v.meta"), "<CVehicles/>");
    refused(pc.mm.deploy(false), "corrupt");
}
