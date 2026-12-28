use nyxara_core::hash::joaat;
use nyxara_core::names::Names;
use nyxara_core::testing::{archive, ctx, Folder};
use nyxara_formats::texttable::making::made;
use nyxara_index::query::Query;
use nyxara_index::search;
use nyxara_index::store::{about, look};
use nyxara_index::update::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// A game with two archives, one of which has another in it, and a loose file.
struct Setup {
    ctx: Ctx,
    folder: Folder,
    game: PathBuf,
    index: PathBuf,
}

const NAMES: &str = "data/lang/american_final\nglobal\ncar_hi\ncar\nmoney_cash\nsecond\n";

impl Setup {
    fn new() -> Setup {
        let (mut ctx, folder) = (ctx(), Folder::new());
        ctx.names = Names::load(Some(folder.file("names.txt", NAMES.as_bytes()))).unwrap();
        folder.file("game/readme.txt", b"hello");
        let (game, index) = (folder.0.join("game"), folder.0.join("index/game.db"));
        let setup = Setup { ctx, folder, game, index };
        setup.put("game/data.rpf", &[("data/lang/american_final.rpf", &archive(&setup.ctx, &[("global", &made(b"Cash\0", &[(joaat("money_cash"), 0)])[..])])), ("other", b"1234")]);
        setup.put("game/pack/cars.rpf", &[("car_hi", b"many"), ("car", b"few"), ("nameless", b"?")]);
        setup
    }

    /// Writes an archive. Each one is some seconds younger than the one before, for that is how a change is seen.
    fn put(&self, path: &str, files: &[(&str, &[u8])]) {
        static LATER: AtomicU64 = AtomicU64::new(0);
        let file = self.folder.file(path, &archive(&self.ctx, files));
        let date = SystemTime::now() + Duration::from_secs(LATER.fetch_add(5, Ordering::Relaxed));
        std::fs::File::options().write(true).open(file).unwrap().set_modified(date).unwrap();
    }

    fn unnamed(name: &str) -> String {
        format!("{:016x}", nyxara_core::hash::name64(name))
    }

    fn plan<'a>(&'a self, tell: Tell, plan: impl FnOnce(&mut Plan<'a>)) -> Totals {
        let mut own = Plan { game: &self.game, without: None, only: &[], again: false, first: None };
        plan(&mut own);
        update(&self.ctx, &self.index, &own, tell).unwrap()
    }

    fn update(&self) -> Totals {
        self.plan(&|_, _| (), |_| ())
    }

    fn find(&self, words: &str, below: &str) -> Vec<String> {
        search::files(&self.index, &Query::read(words).unwrap(), below, 100).unwrap().0.iter().map(|hit| format!("{}/{}", hit.folder, hit.name)).collect()
    }

    fn changes(&self) -> Vec<(String, String)> {
        let base = look(&self.index).unwrap();
        let rows = base.prepare("SELECT change, path FROM changes ORDER BY change, path").unwrap().query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap();
        rows
    }
}

#[test]
fn a_game_is_read_once_and_kept() {
    let (setup, told) = (Setup::new(), Mutex::new(Vec::new()));
    let totals = setup.plan(&|share, text| told.lock().unwrap().push((share, text.to_string())), |_| ());
    assert_eq!((totals.read, totals.archives, totals.files, totals.texts, &totals.failed[..]), (2, 2, 6, 1, &[][..]));
    let told = told.into_inner().unwrap();
    assert!(told.windows(2).all(|two| two[0].0 <= two[1].0) && told.iter().any(|(_, text)| text == "data.rpf"), "{told:?}");
    let base = look(&setup.index).unwrap();
    assert_eq!((about(&base, "finished").unwrap().unwrap(), about(&base, "game").unwrap().unwrap()), ("1".to_string(), setup.game.to_string_lossy().into_owned()));
    let loose: Option<i64> = base.query_row("SELECT entries FROM files WHERE path='readme.txt'", [], |row| row.get(0)).unwrap();
    assert_eq!(loose, None);
    assert_eq!(setup.update().read, 0, "nothing is read twice");
    assert!(setup.changes().is_empty());
    assert_eq!(setup.plan(&|_, _| (), |plan| plan.again = true).read, 2);
}

#[test]
fn files_and_texts_are_found() {
    let setup = Setup::new();
    setup.update();
    assert_eq!(setup.find("car", ""), ["pack/cars.rpf/car", "pack/cars.rpf/car_hi"], "the very name comes first");
    assert_eq!(setup.find("glob|car_", ""), ["data.rpf/data/lang/american_final.rpf/global", "pack/cars.rpf/car_hi"].map(str::to_string));
    assert_eq!(setup.find("car", "data.rpf"), [""; 0]);
    assert_eq!(setup.find("global", "data.rpf/data"), ["data.rpf/data/lang/american_final.rpf/global"]);
    assert_eq!(setup.find("/^car(_hi)?$/", "").len(), 2);
    assert_eq!((setup.find("c?r", ""), setup.find("*_hi in:cars", ""), setup.find("%", "")), (vec!["pack/cars.rpf/car".to_string()], vec!["pack/cars.rpf/car_hi".to_string()], Vec::new()));
    assert_eq!(setup.find("lang/american", ""), ["data.rpf/data/lang/american_final.rpf/global", "data.rpf/data/lang/american_final.rpf"].map(str::to_string));
    assert_eq!(setup.find("type:archive", ""), ["data.rpf/data/lang/american_final.rpf"]);
    assert_eq!((setup.find("size:4", "").len(), setup.find("is:unnamed", "")), (2, vec![format!("data.rpf/{}", Setup::unnamed("other")), format!("pack/cars.rpf/{}", Setup::unnamed("nameless"))]));
    assert_eq!(setup.find(&Setup::unnamed("nameless")[3..12], ""), [format!("pack/cars.rpf/{}", Setup::unnamed("nameless"))], "by a part of the hash");
    assert!(search::files(&setup.index, &Query::read("car").unwrap(), "", 1).unwrap().1, "there are more");

    let said = |words: &str, languages: &[&str]| search::texts(&setup.index, words, &languages.iter().map(|one| one.to_string()).collect::<Vec<_>>(), 10).unwrap();
    let cash = ["data.rpf/data/lang/american_final.rpf/global", "american_final", &format!("{:08x}", joaat("money_cash")), "money_cash", "Cash"].map(str::to_string);
    assert_eq!((said("cas", &[]), said("MONEY", &["american_final"]), said("cash", &["french"]), said("%", &[]).len()), (vec![cash.clone()], vec![cash], Vec::new(), 0));
}

#[test]
fn what_is_different_is_written_down() {
    let setup = Setup::new();
    setup.update();
    setup.put("game/pack/cars.rpf", &[("car", b"longer now"), ("second", b"new"), ("nameless", b"?")]);
    assert_eq!(setup.update().read, 1);
    let change = |what: &str, name: &str| (what.to_string(), format!("pack/cars.rpf/{name}"));
    assert_eq!(setup.changes(), [change("Added", "second"), change("Changed", "car"), change("Removed", "car_hi")]);
    std::fs::remove_file(setup.game.join("pack/cars.rpf")).unwrap();
    let totals = setup.update();
    assert_eq!((totals.read, totals.archives, setup.changes().len(), setup.find("car", "")), (0, 1, 0, Vec::new()));
}

#[test]
fn new_names_are_no_change_of_the_game() {
    let mut setup = Setup::new();
    setup.update();
    setup.ctx.names = Names::load(Some(setup.folder.file("names.txt", format!("{NAMES}other\n").as_bytes()))).unwrap();
    assert_eq!(setup.update().read, 2);
    assert_eq!((setup.find("other", ""), setup.changes()), (vec!["data.rpf/other".to_string()], Vec::new()));
}

#[test]
fn an_archive_that_cannot_be_read_is_tried_again() {
    let setup = Setup::new();
    setup.folder.file("game/broken.rpf", b"9FPR and then nothing");
    let totals = setup.update();
    assert_eq!((totals.read, totals.archives, totals.failed.len(), &totals.failed[0].0[..]), (3, 3, 1, "broken.rpf"));
    assert_eq!(setup.update().read, 1, "only this one");
    // one that could be read before keeps what is known of it
    let cars = setup.game.join("pack/cars.rpf");
    std::fs::write(&cars, b"9FPR").unwrap();
    assert_eq!((setup.update().failed.len(), setup.find("car", "").len()), (2, 2));
    setup.put("game/pack/cars.rpf", &[("car", b"few")]);
    setup.put("game/broken.rpf", &[("second", b"well")]);
    assert_eq!((setup.update().failed.len(), setup.find("car|second", "").len()), (0, 2));
}

#[test]
fn only_some_archives_and_in_which_order() {
    let setup = Setup::new();
    let only = ["CARS.rpf".to_string()];
    assert_eq!(setup.plan(&|_, _| (), |plan| plan.only = &only).archives, 1);
    assert_eq!(about(&look(&setup.index).unwrap(), "finished").unwrap().unwrap(), "0", "there is more to read");

    let first = setup.folder.file("first.txt", b"data|x");
    for (path, right) in [(None, "pack/cars.rpf"), (Some(&first), "data.rpf")] {
        let told = Mutex::new(Vec::new());
        setup.plan(&|_, text| told.lock().unwrap().push(text.to_string()), |plan| (plan.again, plan.first) = (true, path.map(PathBuf::as_path)));
        assert_eq!(told.into_inner().unwrap()[0], right);
    }
}

#[test]
fn another_game_and_a_damaged_index_start_anew() {
    let setup = Setup::new();
    setup.update();
    let other = setup.folder.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    assert_eq!(setup.plan(&|_, _| (), |plan| plan.game = &other).files, 0);
    std::fs::write(&setup.index, b"this is not a database".repeat(100)).unwrap();
    assert_eq!(setup.update().read, 2);
}

#[test]
fn rows_of_archives_that_are_gone_are_cleared() {
    let setup = Setup::new();
    setup.update();
    nyxara_index::store::open(&setup.index, &setup.game.to_string_lossy(), false).unwrap().execute_batch("
        INSERT INTO folders(id, file, path) VALUES(900, 77, 'old.rpf');
        INSERT INTO entries VALUES(77, 900, 'car_old', '', 1, 1, 0, '00', 1, '');
        INSERT INTO texts VALUES(77, 'old.rpf/x', 'Other', '00', '', 'Cash of old');").unwrap();
    assert_eq!(setup.find("car_old", "").len(), 1);
    assert_eq!(setup.update().files, 6);
    assert_eq!((setup.find("car_old", ""), search::texts(&setup.index, "of old", &[], 9).unwrap().len()), (Vec::new(), 0));
}

#[test]
fn a_second_reading_is_told_and_the_index_is_free_while_an_archive_is_read() {
    let setup = Setup::new();
    let (seen, wrote) = (AtomicU64::new(0), AtomicU64::new(0));
    setup.plan(&|_, text| {
        if text.contains("text ") {
            let own = Plan { game: &setup.game, without: None, only: &[], again: false, first: None };
            let error = update(&setup.ctx, &setup.index, &own, &|_, _| ()).unwrap_err().to_string();
            assert!(error.contains("already being read") && !error.contains("locked"), "{error}");
            // nothing holds the index now: somebody else could write at once
            let other = Connection::open(&setup.index).unwrap();
            other.busy_timeout(Duration::ZERO).unwrap();
            wrote.fetch_add(other.execute("INSERT OR REPLACE INTO about VALUES('test', '1')", []).unwrap() as u64, Ordering::Relaxed);
            seen.fetch_add(1, Ordering::Relaxed);
        }
    }, |_| ());
    assert!(seen.into_inner() > 0 && wrote.into_inner() > 0);
    assert_eq!(setup.update().read, 0, "and afterwards it can be read again");
}

#[test]
fn a_regular_expression_fits_a_name_with_and_without_its_ending() {
    let query = |line: &str| Query::read(line).unwrap();
    for (line, name, right) in [("/^car_hi$/", "car_hi.zft", true), ("/zft$/", "car_hi.zft", true), ("/^car$/", "car_hi.zft", false), ("/^nameless$/", "nameless", true)] {
        let nyxara_index::query::Name::Pattern(pattern) = &query(line).names[0][0] else { panic!("{line}") };
        assert_eq!(search::fits(pattern, name), right, "{line} {name}");
    }
}

#[test]
fn mods_in_the_folder_of_the_game_are_left_out() {
    let setup = Setup::new();
    let mods = setup.game.join("mods");
    setup.put("game/mods/rpf/data.rpf", &[("car", b"x")]);
    assert_eq!(setup.plan(&|_, _| (), |plan| plan.without = Some(&mods)).archives, 2);
    assert_eq!(setup.update().archives, 3);
}

#[test]
fn a_language_is_where_the_text_is() {
    for (path, right) in [("data.rpf/data/lang/french_final.rpf/global", "french_final"), ("a/LANG/german/x", "german"), ("a.rpf/lang/x", "Other"), ("a.rpf/x", "Other"), ("lang/.rpf/x", "Other")] {
        assert_eq!(language(path), right, "{path}");
    }
}
