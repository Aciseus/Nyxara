use nyxara_core::platform::XBOX_SERIES;
use nyxara_core::table::{NAME, PLACE, RESOURCE_PLACE};
use nyxara_engine::pack::*;
use nyxara_engine::tests::{archive, ctx, with_columns, Folder};
use nyxara_formats::pso::making::{Making, Put};
use nyxara_formats::texttable::making::table;

fn given(files: &[(&str, &Path)]) -> Vec<Given> {
    files.iter().map(|(path, file)| (path.to_string(), file.to_path_buf())).collect()
}

/// A game with one archive, `a.rpf`.
struct Game {
    ctx: Ctx,
    folder: Folder,
}

impl Game {
    fn new(files: &[(&str, &[u8])]) -> Game {
        let (ctx, folder) = (ctx(), Folder::new());
        folder.file("game/a.rpf", &archive(&ctx, files));
        Game { ctx, folder }
    }

    fn root(&self) -> PathBuf {
        self.folder.0.join("game")
    }

    /// What is wrong with these files.
    fn errors(&self, files: &[(&str, &Path)]) -> Vec<String> {
        let mut builder = Builder::new(&self.ctx);
        for job in jobs(&self.root(), given(files)).0 {
            builder.job(&self.root(), job, None).unwrap();
        }
        // building has to fail for the same reasons, and leave nothing
        let out = self.folder.0.join("out");
        assert_eq!(build(&self.ctx, &self.root(), given(files), &out).is_err(), !builder.findings.errors.is_empty());
        assert!(!out.exists());
        builder.findings.errors
    }

    /// What a file of the archive has in it once these files are packed.
    fn packed(&self, files: &[(&str, &Path)], path: &str) -> Vec<u8> {
        let out = self.folder.0.join("out");
        assert_eq!(put(&self.ctx, build(&self.ctx, &self.root(), given(files), &out).unwrap()).unwrap(), ["a.rpf"]);
        let contents = self.ctx.read(&format!("{}/{path}", out.join("a.rpf").display())).unwrap();
        std::fs::remove_dir_all(out).unwrap();
        contents
    }
}

#[test]
fn names_tell_what_a_file_changes() {
    let form = |path| form_of(path, &["lua"]);
    for (path, file) in [
        ("a.rpf/lang.rpf/global.json", "a.rpf/lang.rpf/global"), ("a.rpf/x.zmap.XML", "a.rpf/x.zmap"), ("a.rpf/s.zscript.lua", "a.rpf/s.zscript"), ("x.json", "x"),
        ("a.rpf/x.meta.patch.json", "a.rpf/x.meta"), ("a.rpf/x.meta/.patch.json", "a.rpf/x.meta"),
        ("a.rpf/UI/Hud.ZTD/Map.PNG", "a.rpf/UI/Hud.ZTD"), ("a.rpf/ui/hud.ztd/map.dds", "a.rpf/ui/hud.ztd"), ("data/ui.ttpf/map.png", "data/ui.ttpf"),
        ("a.rpf/x.awc/003_0427cff8.wav", "a.rpf/x.awc"), ("a.rpf/x.awc/new_door.opus", "a.rpf/x.awc"), ("a.rpf/new_door.awc.opus", "a.rpf/new_door.awc"), ("a.rpf/ui/map.png", "a.rpf/ui/map"),
    ] {
        assert_eq!(form(path), Some(file), "{path}");
    }
    for path in ["a.rpf/data/version.txt", "a.rpf/x", "a.rpf/s.py"] {
        assert_eq!(form(path), None);
    }
}

#[test]
fn files_that_go_nowhere_are_left_out() {
    let game = Game::new(&[("lang", &table()), ("inner.rpf", &archive(&ctx(), &[("x/y.txt", b"old")]))]);
    let own = game.folder.0.join("mod");
    game.folder.file("mod/readme.txt", b"hello");
    game.folder.file("mod/A.RPF/lang.json", br#"{"0x7C407083": "Money"}"#);
    game.folder.file("mod/a.rpf/inner.rpf/x/y.txt", b"new");
    let (sorted, lost) = jobs(&game.root(), files_in(&own).unwrap());
    assert!(sorted.len() == 1 && sorted[0].files.len() == 2 && lost.len() == 1 && lost[0].contains("readme.txt is left out"), "{lost:?}");

    let out = game.folder.0.join("out");
    pack(&game.ctx, &game.root(), &own, &out).unwrap();
    let read = |path: &str| game.ctx.read(&format!("{}/a.rpf/{path}", out.display())).unwrap();
    assert_eq!(read("inner.rpf/x/y.txt"), b"new");
    assert_eq!(texttable::entries(&read("lang")).unwrap().unwrap()[0].1, "Money");
    // the second time an archive is replaced
    pack(&game.ctx, &game.root(), &own, &out).unwrap();
    assert_eq!(files_in(&out).unwrap().len(), 1);
    check(&game.ctx, &game.root(), &own, None).unwrap();
}

#[test]
fn a_list_decides_which_files_a_mod_has() {
    let folder = Folder::new();
    folder.file("a.rpf/x", b"");
    folder.file("a.rpf/Y", b"");
    assert_eq!(files_of(&folder.0).unwrap().0.len(), 2);
    folder.file(mods::about::FILE, br#"{"name": "m", "files": ["a.rpf/y"]}"#);
    let (files, skipped) = files_of(&folder.0).unwrap();
    assert_eq!(files.iter().map(|(path, _)| &path[..]).collect::<Vec<_>>(), ["a.rpf/Y"]);
    assert!(skipped.len() == 1 && skipped[0].contains("does not list it"), "{skipped:?}");
    folder.file(mods::about::FILE, b"{");
    assert!(files_of(&folder.0).is_err());
}

#[test]
fn whole_files_and_forms_come_in_the_order_of_the_mods() {
    let game = Game::new(&[("lang", &table()), ("x.meta", b"one two")]);
    // the byte tells the two tables apart, the game does not read it
    const MARK: usize = 0xF0;
    let mut other = table();
    other[MARK] = 0xAA;
    let whole = game.folder.file("other", &other);
    let form = game.folder.file("lang.json", br#"{"0x7C407083": "Money"}"#);
    let text = |contents: &[u8]| texttable::entries(contents).unwrap().unwrap()[0].1.clone();
    let both = game.packed(&[("a.rpf/lang", &whole), ("a.rpf/lang.json", &form)], "lang");
    assert_eq!((both[MARK], text(&both)), (0xAA, "Money".to_string()));
    assert_eq!(game.packed(&[("a.rpf/lang.json", &form), ("a.rpf/lang", &whole)], "lang"), other);
    // a patch can lie next to the file's name, or in a folder of it
    let patch = r#"{"sha256": "HASH", "patches": [{"find": "one", "replace": "1"}]}"#;
    let hash: String = <sha2::Sha256 as sha2::Digest>::digest(b"one two").iter().map(|byte| format!("{byte:02x}")).collect();
    let patch = game.folder.file("x.patch.json", patch.replace("HASH", &hash).as_bytes());
    for path in ["a.rpf/x.meta.patch.json", "a.rpf/x.meta/.patch.json"] {
        assert_eq!(game.packed(&[(path, &patch)], "x.meta"), b"1 two");
    }
    let new = game.folder.file("new", b"new");
    assert_eq!(game.packed(&[("a.rpf/data/new.txt", &new)], "data/new.txt"), b"new");
}

#[test]
fn wrong_files_are_found_before_the_game_reads_them() {
    let ctx = ctx();
    let inner = archive(&ctx, &[("one", &[1; 0x3000]), ("two", &[2; 0x3000]), ("three", &[3; 0x3000])]);
    let game = Game::new(&[("lang", &table()), ("inner.rpf", &inner), ("x.txt", b"text")]);
    let error = |path: &str, bytes: &[u8]| {
        let errors = game.errors(&[(path, &game.folder.file("given", bytes))]);
        assert!(errors.len() < 2, "{errors:?}");
        errors.into_iter().next().unwrap_or_default()
    };
    assert_eq!([error("a.rpf/inner.rpf", &inner), error("a.rpf/lang", &table()), error("a.rpf/x.txt", b"other")], ["", "", ""]);

    assert!(error("a.rpf/inner.rpf", b"text").contains("the game has an archive here, but the new file is something else"));
    assert!(error("a.rpf/inner.rpf", &inner[..inner.len() - 16]).contains("and with it 1 of its files"));
    assert!(error("a.rpf/inner.rpf", &inner[..inner.len() - 0x5000]).contains("and with it 2 of its files"));
    assert!(error("a.rpf/inner.rpf", &inner[..0x48]).starts_with("a.rpf/inner.rpf: "));
    for rest in [0, 0xFF] {
        let mut broken = table();
        broken[0x60..].fill(rest);
        assert!(error("a.rpf/lang", &broken).contains("the game has a table of texts here, but the new file cannot be read as one"));
    }
    // a form of another kind is not taken for a new file
    let lang = game.ctx.name(&Archive::open(&ctx.exe, &game.root().join("a.rpf")).unwrap().entries.iter().find(|entry| entry.name == nyxara_core::hash::name64("lang")).unwrap().clone());
    let wrong = error("a.rpf/lang.png", b"\x89PNG");
    assert!(wrong.starts_with(&format!("a.rpf/{lang}: ")) && wrong.contains("It takes texts, as .json"), "{wrong}");
    // an archive cannot be replaced and changed at once
    let (whole, file) = (game.folder.file("whole", &inner), game.folder.file("file", b"x"));
    let both = game.errors(&[("a.rpf/inner.rpf/one", &file), ("a.rpf/inner.rpf", &whole)]);
    assert!(both.len() == 1 && both[0].contains("Only one of the two"), "{both:?}");
}

#[test]
fn what_cannot_be_written_is_said_of_the_right_file() {
    let ctx = ctx();
    // without a column for the place of other files, nothing can be added
    let resources = with_columns(&ctx, &[(NAME, 8), (RESOURCE_PLACE, 20)], &[]);
    let game = Game::new(&[("inner.rpf", &resources), ("lang", &table())]);
    let file = game.folder.file("file", b"x");
    let errors = game.errors(&[("a.rpf/inner.rpf/new.txt", &file), ("a.rpf/other.txt", &file)]);
    let inner = game.ctx.name(&Archive::open(&ctx.exe, &game.root().join("a.rpf")).unwrap().entries.iter().find(|entry| entry.kind == ARCHIVE).unwrap().clone());
    assert!(errors.len() == 1 && errors[0].starts_with(&format!("a.rpf/{inner}/new.txt: ")) && errors[0].contains("the archive holds resources only"), "{errors:?}");
    // an archive that can never be written is named once, not for each of its files
    std::fs::write(game.root().join("a.rpf"), with_columns(&ctx, &[(PLACE, 24)], &[])).unwrap();
    let errors = game.errors(&[("a.rpf/one", &file), ("a.rpf/two", &file)]);
    assert!(errors.len() == 1 && errors[0].starts_with("a.rpf: "), "{errors:?}");
}

#[test]
fn game_data_in_resources_is_told_from_texts() {
    let making = Making::default().class(0xB2, 4, &[(0x61, 0, 21, 0, 0)]).block(0xB2, &[Put::Word(7)]);
    let (data, first) = making.resource(1);
    let kind = |bytes: &[u8]| Kind::of(&XBOX_SERIES, "x.zmt", bytes, first);
    assert_eq!([kind(&data), kind(&table()), kind(b"text")], [Some(DataResource), Some(Texts), None]);
    let problem = |bytes: &[u8], name: &str| unreadable(&XBOX_SERIES, bytes, name, first);
    assert_eq!([problem(&data, "x.zmt"), problem(&table(), "t"), problem(b"text", "x.txt")], [None, None, None]);
    let mut broken = data.clone();
    broken[0x40..].fill(0xFF);
    assert!(problem(&broken, "x.zmt").unwrap().starts_with("this is a resource with game data, but it cannot be read: "));
    assert!(problem(b"ADAT\x01\0\0\xFF", "x.awc").unwrap().starts_with("this is a bank of sounds, but"));
}

#[test]
fn all_archives_get_in_place_or_none() {
    let (ctx, folder) = (ctx(), Folder::new());
    for name in ["game/a.rpf", "game/dlc/b.rpf"] {
        folder.file(name, &archive(&ctx, &[("x", b"old")]));
    }
    let (game, out, file) = (folder.0.join("game"), folder.0.join("out"), folder.file("x", b"new"));
    let build = || build(&ctx, &game, given(&[("a.rpf/x", &file), ("dlc/b.rpf/x", &file)]), &out);
    let there = || files_in(&out).unwrap_or_default().into_iter().map(|(path, _)| path).collect::<Vec<_>>();
    drop(build().unwrap());
    assert!(!out.exists());
    folder.file("out/a.rpf", b"before");
    // a folder is in the way of the second one
    folder.file("out/dlc/b.rpf/file", b"");
    assert!(put(&ctx, build().unwrap()).is_err());
    assert_eq!(there(), ["a.rpf", "dlc/b.rpf/file"]);
    assert_eq!(std::fs::read(out.join("a.rpf")).unwrap(), b"before");
    std::fs::remove_dir_all(out.join("dlc")).unwrap();
    assert_eq!(put(&ctx, build().unwrap()).unwrap(), ["a.rpf", "dlc/b.rpf"]);
    assert_eq!(there(), ["a.rpf", "a.rpf.old", "dlc/b.rpf"]);
    assert_eq!(std::fs::read(out.join("a.rpf.old")).unwrap(), b"before");
    // the game itself is never written to
    let own = nyxara_engine::pack::build(&ctx, &game, given(&[("a.rpf/x", &file)]), &game).map(drop).unwrap_err().to_string();
    assert!(own.contains("the game's own file") && files_in(&game).unwrap().len() == 2, "{own}");
}
