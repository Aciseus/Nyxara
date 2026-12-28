use nyxara_engine::mods::*;
use nyxara_engine::pack::files_in;
use nyxara_engine::tests::{archive, ctx, Folder};
use nyxara_formats::texttable::making::table;
use package::{Diff, Row};

const TEXT: &[u8] = br#"{"0x7C407083": "Money"}"#;

/// A game with `a.rpf` and `b.rpf`, and a mods folder.
struct Setup {
    ctx: Ctx,
    folder: Folder,
    game: PathBuf,
    root: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let (ctx, folder) = (ctx(), Folder::new());
        folder.file("game/a.rpf", &archive(&ctx, &[("hello.txt", b"hello"), ("w.xml", b"<w/>")]));
        folder.file("game/b.rpf", &archive(&ctx, &[("lang", &table())]));
        let (game, root) = (folder.0.join("game"), folder.0.join("mods"));
        let setup = Setup { ctx, folder, game, root };
        setup.version("1.0.2.1");
        setup
    }

    fn version(&self, version: &str) {
        let text = format!("<?xml version=\"1.0\"?>\n<Package xmlns=\"urn:x\"><!-- <Identity Version=\"9\"/> -->\n<Identity Name=\"x\" Version=\"{version}\" /></Package>");
        self.folder.file("game/appxmanifest.xml", text.as_bytes());
    }

    /// The folder of a mod with these files.
    fn made(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let folder = format!("made/{name}");
        for (path, bytes) in files {
            self.folder.file(&format!("{folder}/{path}"), bytes);
        }
        let list: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
        self.folder.file(&format!("{folder}/{}", about::FILE), json!({ "name": name, "build": "1.0.2.1", "files": list }).to_string().as_bytes());
        self.folder.0.join(folder)
    }

    fn install(&self, folder: &Path) -> Result<()> {
        install(&self.ctx, &self.game, &self.root, folder, false)
    }

    fn installed(&self, name: &str, files: &[(&str, &[u8])]) {
        self.install(&self.made(name, files)).unwrap();
    }

    fn uninstall(&self, name: &str) -> Result<()> {
        uninstall(&self.ctx, &self.game, &self.root, name)
    }

    fn list(&self) -> Result<()> {
        list(&self.ctx, &self.root, Some(&self.game))
    }

    /// Everything in the mods folder.
    fn all(&self) -> BTreeMap<String, Vec<u8>> {
        if !self.root.exists() {
            return BTreeMap::new();
        }
        files_in(&self.root).unwrap().into_iter().map(|(path, file)| (path, std::fs::read(file).unwrap())).collect()
    }

    fn order(&self) -> Vec<String> {
        List::read(&self.root).unwrap().mods.iter().map(|about| about.name().to_string()).collect()
    }

    /// What the game reads from a new archive.
    fn reads(&self, path: &str) -> Vec<u8> {
        self.ctx.read(&self.root.join(ARCHIVES).join(path).display().to_string()).unwrap()
    }
}

fn failed(result: Result<()>, text: &str) {
    let error = format!("{:#}", result.expect_err(text));
    assert!(error.contains(text), "{error}");
}

fn mods(list: &[(&str, &[&str])]) -> List {
    List { mods: list.iter().map(|(name, files)| About(json!({ "name": name, "files": files }))).collect(), ..List::default() }
}

#[test]
fn a_mod_comes_and_goes() {
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/hello.txt", b"one")]);
    assert_eq!(setup.all().into_keys().collect::<Vec<_>>(), ["nyxara/lock", "nyxara/mods.json", "nyxara/packages/One/a.rpf/hello.txt", "nyxara/packages/One/nyxara-mod.json", "rpf/a.rpf"]);
    assert_eq!(setup.reads("a.rpf/hello.txt"), b"one");
    // of two mods the later one wins, until the order changes
    setup.installed("Two", &[("a.rpf/hello.txt", b"two"), ("b.rpf/lang.json", TEXT)]);
    assert_eq!(setup.reads("a.rpf/hello.txt"), b"two");
    order(&setup.ctx, &setup.game, &setup.root, "two", 1).unwrap();
    assert_eq!((setup.reads("a.rpf/hello.txt"), setup.order()), (b"one".to_vec(), vec!["Two".to_string(), "One".to_string()]));
    failed(order(&setup.ctx, &setup.game, &setup.root, "Two", 3), "only 1 to 2");
    // a new version stays where it is, and what it no longer has goes
    setup.installed("Two", &[("a.rpf/hello.txt", b"2")]);
    assert_eq!(setup.order(), ["Two", "One"]);
    let all = setup.all();
    assert!(!all.contains_key("rpf/b.rpf") && !all.keys().any(|path| path.contains('~') || path.contains("lang")), "{:?}", all.keys());
    setup.uninstall("ONE").unwrap();
    assert_eq!(setup.reads("a.rpf/hello.txt"), b"2");
    failed(setup.uninstall("One"), "no installed mod called One");
    setup.uninstall("Two").unwrap();
    assert!(setup.root.read_dir().unwrap().next().is_none());
}

#[test]
fn a_change_happens_as_a_whole_or_not_at_all() {
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/hello.txt", b"one")]);
    let before = setup.all();
    // the second archive cannot be built
    let broken = setup.made("Two", &[("a.rpf/hello.txt", b"two"), ("b.rpf/lang.json", b"{ broken")]);
    failed(setup.install(&broken), "so nothing was changed");
    assert_eq!(setup.all(), before);
    let other = setup.folder.0.join("other");
    assert!(install(&setup.ctx, &setup.game, &other, &broken, false).is_err() && !other.exists());
    // the second archive cannot get to its place
    setup.folder.file("mods/rpf/b.rpf/x", b"");
    let good = setup.made("Two", &[("a.rpf/hello.txt", b"two"), ("b.rpf/lang.json", TEXT)]);
    failed(setup.install(&good), "replacing");
    std::fs::remove_dir_all(setup.root.join("rpf/b.rpf")).unwrap();
    assert_eq!(setup.all(), before);
    // Windows has no folders with such long names
    let long = setup.made("long", &[("a.rpf/hello.txt", b"two")]);
    let about = json!({ "name": "n".repeat(256), "build": "1.0.2.1", "files": ["a.rpf/hello.txt"] });
    std::fs::write(long.join(about::FILE), about.to_string()).unwrap();
    assert!(setup.install(&long).is_err());
    assert_eq!(setup.all(), before);
    // the archives that a mod is not about are not touched, even if they could not be built now
    setup.install(&good).unwrap();
    setup.folder.file("mods/nyxara/packages/Two/b.rpf/lang.json", b"{ broken");
    let time = || setup.root.join("rpf/b.rpf").metadata().unwrap().modified().unwrap();
    let (now, built) = (setup.all(), time());
    failed(redeploy(&setup.ctx, &setup.game, &setup.root), "lang.json");
    assert_eq!((setup.all(), time()), (now, built));
    setup.installed("Three", &[("a.rpf/hello.txt", b"three")]);
    setup.uninstall("One").unwrap();
    assert_eq!((time(), setup.reads("a.rpf/hello.txt")), (built, b"three".to_vec()));
}

/// The computer goes off in the middle: what is on the disk then is put there by hand.
#[test]
fn the_next_command_undoes_what_was_not_finished() {
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/hello.txt", b"one")]);
    let before = setup.all();
    let undone = |undo: &[(&str, bool)]| {
        let mut list = List::read(&setup.root).unwrap();
        list.undo = undo.iter().map(|(path, had)| (path.to_string(), *had)).collect();
        list.write().unwrap();
        setup.list().unwrap();
        assert_eq!(setup.all(), before);
    };
    // two archives are in place, one of them new
    setup.folder.file("mods/rpf/a.rpf.old", &before["rpf/a.rpf"]);
    setup.folder.file("mods/rpf/a.rpf", b"new");
    setup.folder.file("mods/rpf/dlc/b.rpf", b"new");
    setup.folder.file("mods/rpf/dlc/b.rpf.partial", b"");
    setup.folder.file("mods/nyxara/packages/Two/a.rpf/hello.txt", b"two");
    undone(&[("a.rpf", true), ("dlc/b.rpf", false)]);
    assert!(!setup.root.join("rpf/dlc").exists() && !setup.root.join("nyxara/packages/Two").exists());
    // none is yet
    setup.folder.file("mods/nyxara/packages/One~new/a.rpf/hello.txt", b"new");
    undone(&[("a.rpf", true)]);
    // the mod's own files are changed as well, or on the way
    let packages = setup.root.join("nyxara/packages");
    for new in [true, false] {
        std::fs::rename(packages.join("One"), packages.join("One~old")).unwrap();
        if new {
            setup.folder.file("mods/nyxara/packages/One/a.rpf/hello.txt", b"new");
        }
        undone(&[("a.rpf", true)]);
    }
    // the new list was already written, so this is only cleaned up
    setup.folder.file("mods/rpf/a.rpf.old", b"older");
    setup.folder.file("mods/nyxara/packages/One~old/a.rpf/hello.txt", b"older");
    undone(&[]);
}

#[cfg(windows)]
#[test]
fn an_older_version_that_cannot_be_removed_stops_the_next_change() {
    use std::os::windows::fs::OpenOptionsExt;
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/hello.txt", b"one")]);
    let before = setup.all();
    let file = setup.folder.file("mods/nyxara/packages/One~old/x", b"");
    let open = OpenOptions::new().write(true).share_mode(0).open(&file).unwrap();
    failed(setup.install(&setup.made("One", &[("a.rpf/hello.txt", b"1")])), "is left from an older change");
    drop(open);
    setup.list().unwrap();
    assert_eq!(setup.all(), before);
}

#[test]
fn only_one_command_changes_the_folder() {
    let setup = Setup::new();
    let made = setup.made("One", &[("a.rpf/hello.txt", b"one")]);
    setup.install(&made).unwrap();
    let held = Held::new(&setup.root).unwrap();
    let draft = setup.folder.file("mods/rpf/b.rpf.partial", b"half");
    setup.list().unwrap();
    assert!(draft.exists());
    failed(setup.uninstall("One"), "something else is changing the mods");
    drop(held);
    setup.list().unwrap();
    assert!(!draft.exists());
    // a list that is damaged is no empty one
    let (file, good) = (setup.root.join("nyxara/mods.json"), setup.all());
    for damaged in ["", "[]", "{}", r#"{"mods": 1}"#] {
        std::fs::write(&file, damaged).unwrap();
        assert!(setup.list().is_err() && setup.install(&made).is_err() && setup.root.join("nyxara/packages/One").is_dir());
    }
    std::fs::write(&file, &good["nyxara/mods.json"]).unwrap();
    assert_eq!(setup.all(), good);
}

#[test]
fn mods_are_installed_as_they_say() {
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/w.xml", b"<one/>"), ("readme.txt", b"")]);
    // a file outside of all archives is not needed
    assert!(!setup.all().contains_key("nyxara/packages/One/readme.txt"));
    let list = List::read(&setup.root).unwrap();
    assert_eq!((list.mods[0].files().collect::<Vec<_>>(), &list.whole[..]), (vec!["a.rpf/w.xml"], &["a.rpf/w.xml".to_string()][..]));
    failed(setup.install(&setup.made("Two", &[("readme.txt", b"")])), "nothing to install");
    failed(setup.install(&setup.made("ONE", &[("a.rpf/w.xml", b"")])), "Windows takes ONE for the same folder");
    failed(setup.install(&setup.folder.0), "which makes a folder a mod");

    let first = setup.made("First", &[("a.rpf/w.xml", b"<first/>")]);
    std::fs::write(first.join(about::FILE), json!({ "name": "First", "build": "1.0.2.1", "order": 1, "files": ["a.rpf/w.xml"] }).to_string()).unwrap();
    setup.install(&first).unwrap();
    assert_eq!((setup.order(), setup.reads("a.rpf/w.xml")), (vec!["First".to_string(), "One".to_string()], b"<one/>".to_vec()));

    // an update of the game
    setup.version("1.0.3.0");
    let two = setup.made("Two", &[("b.rpf/lang.json", TEXT)]);
    failed(setup.install(&two), "is for version 1.0.2.1 of the game, and this is 1.0.3.0");
    setup.folder.file("game/a.rpf", &archive(&setup.ctx, &[("w.xml", b"<w/>"), ("new.txt", b"new")]));
    // everything is built again, although this mod is about another archive
    install(&setup.ctx, &setup.game, &setup.root, &two, true).unwrap();
    assert_eq!((setup.reads("a.rpf/new.txt"), List::read(&setup.root).unwrap().version), (b"new".to_vec(), "1.0.3.0".to_string()));
    std::fs::remove_file(setup.root.join("rpf/a.rpf")).unwrap();
    setup.uninstall("Two").unwrap();
    assert_eq!(setup.reads("a.rpf/w.xml"), b"<one/>");
}

#[test]
fn a_folder_is_made_a_mod() {
    let setup = Setup::new();
    let folder = setup.folder.0.join("own");
    for path in ["a.rpf/hello.txt", "a.rpf/Thumbs.db", "a.rpf/.DS_Store", "readme.txt", "c.rpf/x.txt"] {
        setup.folder.file(&format!("own/{path}"), b"x");
    }
    let about = |name: &str, order: Value| json!({ "name": name, "build": "1.0.2.1", "order": order });
    for wrong in [about("a.", Value::Null), about("a", json!(0))] {
        assert!(init(&folder, wrong, None).is_err() && !folder.join(about::FILE).exists());
    }
    let listed = |game: Option<&Path>| {
        init(&folder, about("Own", Value::Null), game).unwrap();
        About::read(&folder).unwrap().files().map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(listed(None), ["a.rpf/hello.txt", "c.rpf/x.txt"]);
    assert_eq!(listed(Some(&setup.game)), ["a.rpf/hello.txt"]);
    setup.install(&folder).unwrap();
}

#[test]
fn clashes_are_found_by_what_the_files_change() {
    let clash = |list: &List, plugins: &[&str]| -> Vec<(String, String)> {
        let named = |users: Vec<(usize, bool)>| users.into_iter().map(|(number, form)| (list.mods[number].name(), form)).collect::<Vec<_>>();
        list.clashes(plugins).into_iter().map(|(path, users)| (path, outcome(&named(users)))).collect()
    };
    let one = |list: &List, path: &str, text: &str| assert_eq!(clash(list, &[]), [(path.to_string(), text.to_string())]);
    let merged = "the changes of all are in it, and B wins where they change the same";
    one(&mods(&[("A", &["a.rpf/w.xml"]), ("B", &["A.RPF/W.xml"])]), "a.rpf/w", merged);
    let whole = List { whole: vec!["a.rpf/w.xml".into()], ..mods(&[("A", &["a.rpf/w.xml"]), ("B", &["A.RPF/W.xml"])]) };
    one(&whole, "a.rpf/w.xml", "the file of B is taken, so the changes before it are gone");
    one(&mods(&[("A", &["a.rpf/t", "a.rpf/t.json"]), ("B", &["a.rpf/t.json"])]), "a.rpf/t", "the file of A is taken, with the changes of A, B");
    one(&mods(&[("A", &["a.rpf/x.ztd/one.png"]), ("B", &["a.rpf/x.ztd"]), ("C", &["a.rpf/x.ztd/two.dds"])]), "a.rpf/x.ztd", "the file of B is taken, so the changes before it are gone, with the changes of C");
    assert!(clash(&mods(&[("A", &["a.rpf/t", "a.rpf/t.json"]), ("B", &["a.rpf/u"])]), &[]).is_empty());

    // names with and without the ending of a type
    let typed = |files: [&str; 3]| List { types: vec!["zmap".into(), "zldbmt".into()], ..mods(&[("A", &files[..1]), ("C", &files[1..2]), ("B", &files[2..])]) };
    one(&typed(["a.rpf/t.zldbmt.json", "a.rpf/t.json", "a.rpf/t.zldbmt.json"]), "a.rpf/t.zldbmt", merged);
    assert!(clash(&typed(["a.rpf/m.zmap.xml", "a.rpf/m.zldbmt.json", "a.rpf/m.lua"]), &[]).is_empty());
    let plugin = mods(&[("A", &["a.rpf/c.meta.lua"]), ("B", &["a.rpf/c.meta"])]);
    assert_eq!((clash(&plugin, &[]).len(), clash(&plugin, &["lua"]).len()), (0, 1));
}

#[test]
fn an_update_of_the_game_names_the_mods_it_is_about() {
    let row = |path: &str| Row { path: path.into(), size: 1, stored: 1, digest: None };
    let changed = ["a.rpf/list.xml", "a.rpf/t"].map(|path| (row(path), row(path))).into();
    let diff = Diff { added: vec![row("a.rpf/new")], removed: vec![row("b.rpf/Gone")], changed };
    let list = mods(&[("A", &["A.rpf/list.xml", "a.rpf/t.json", "a.rpf/t", "a.rpf/other.json"]), ("B", &["b.rpf/gone.xml", "a.rpf/new"])]);
    let lines: Vec<String> = hit(&list.mods, &diff, &[]).into_iter().map(|line| line.split(", so").next().unwrap().to_string()).collect();
    assert_eq!(lines, ["A: the update changed A.rpf/list.xml", "A: the update changed a.rpf/t", "B: the update removed b.rpf/gone"]);
}

#[test]
fn reads_come_from_the_log() {
    assert_eq!(read_line("read C:\\my mods\\rpf\\a.rpf 0x1000 +0x20"), Some(("C:\\my mods\\rpf\\a.rpf", 0x1000..0x1020)));
    for line in ["", "read a.rpf", "wrote a.rpf 0x1 +0x2", "read a.rpf 0xffffffffffffffff +0x2", "read a.rpf x +0x2"] {
        assert_eq!(read_line(line), None);
    }
    let setup = Setup::new();
    setup.installed("One", &[("a.rpf/hello.txt", b"one")]);
    failed(reads(&setup.ctx, &setup.game, &setup.root), "nyxara_mods.log");
    let open = |file: &Path| Archive::open(&setup.ctx.exe, file).unwrap();
    let (new, own) = (open(&setup.root.join("rpf/a.rpf")), open(&setup.game.join("a.rpf")));
    let mut found = Vec::new();
    find_reads(&setup.ctx, &new, Some(&own), &[0..new.len], &mut found).unwrap();
    assert_eq!((found.len(), found.iter().filter(|(_, changed)| *changed).count()), (2, 1));
    found.clear();
    find_reads(&setup.ctx, &new, Some(&own), &[0..1], &mut found).unwrap();
    assert!(found.is_empty());
}

#[test]
fn what_is_refused_is_tried_again() {
    use std::io::{Error, ErrorKind};
    let mut left = 2;
    let done = patient(|| {
        left -= 1;
        if left > 0 { Err(Error::from_raw_os_error(32)) } else { Ok("done") }
    });
    assert_eq!((done.unwrap(), left), ("done", 0));
    let mut tries = 0;
    let missing: std::io::Result<()> = patient(|| {
        tries += 1;
        Err(ErrorKind::NotFound.into())
    });
    assert!(missing.is_err() && tries == 1);
}
