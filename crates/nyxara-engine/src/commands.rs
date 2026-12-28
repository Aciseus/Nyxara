//! The tasks of the engine, as its arguments name them.

use clap::{Args, Parser, Subcommand};
use nyxara_core::context::{split, Ctx};
use nyxara_core::error::{bail, Result};
use nyxara_core::{exe::Exe, names::Names, short::Short};
use nyxara_engine::{collect, edit, listing, mods, pack, package, serve};
use nyxara_formats::{convert, places, surface, ttpf};
use nyxara_index::{naming, words};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Reads, converts, checks and rebuilds the archives of GTA VI.
///
/// PATH is an archive or a file in it: levels.rpf/vehicles.rpf/picador.zft
#[derive(Parser)]
#[command(name = "nyxara --engine", version)]
struct Line {
    #[command(flatten)]
    common: Common,
    #[command(subcommand)]
    task: Task,
}

/// What every task can be given.
#[derive(Args)]
struct Common {
    /// Print JSON: an object on each line
    #[arg(global = true, long)]
    json: bool,
    /// The list of file names. Without it: the one in NYXARA_NAMES, or names.txt in Nyxara's folder
    #[arg(global = true, long = "names", value_name = "FILE")]
    list: Option<PathBuf>,
    /// The game's program, which has the keys. Without it: the one in the archive's folder or a folder above
    #[arg(global = true, long = "exe", value_name = "FILE")]
    program: Option<PathBuf>,
    /// What the game runs with, which decides where mods go if --mods does not say it
    #[arg(global = true, long, value_enum)]
    layer: Option<mods::Layer>,
}

#[derive(Subcommand)]
enum Task {
    #[command(flatten)]
    Show(Show),
    #[command(flatten)]
    Save(Save),
    #[command(flatten)]
    Search(Search),
    #[command(flatten)]
    Write(Write),
    /// The list of file names
    #[command(subcommand)]
    Names(List),
    /// Mods made of files for the archives
    #[command(subcommand)]
    Mod(Mods),
}

/// The archive or the file in one that a task is about.
#[derive(Args)]
struct At {
    #[arg(value_name = "PATH")]
    path: String,
}

/// Tasks that print something about one archive or file.
#[derive(Subcommand)]
enum Show {
    /// Describe an archive, or a film in one
    Info(At),
    /// Say everything about an archive, also a damaged one, or about a file in one: every number in the header, whether the
    /// table of contents looks encrypted, and what is wrong
    Inspect(At),
    /// List the files of an archive
    #[command(visible_alias = "list")]
    Ls {
        #[command(flatten)]
        at: At,
        #[command(flatten)]
        look: listing::Look,
    },
    /// List all files of an archive and the archives in it, with eight values each and tabs between them: path, type,
    /// size, stored size, place, name hash, whether the name is known (0 or 1), digest
    Catalog(At),
    /// Write the decrypted table of contents of an archive to the output
    Toc(At),
    /// List all texts of an archive as JSON: [path, key, label, text]
    Texts(At),
    /// List the readable texts in a file
    Strings {
        #[command(flatten)]
        at: At,
        /// Only those with at least this many letters
        #[arg(long = "min", value_name = "LETTERS", default_value = "6")]
        least: usize,
    },
    /// Write the contents of a file to the output
    Cat {
        #[command(flatten)]
        at: At,
        /// As they are stored, neither decrypted nor unpacked
        #[arg(long = "raw")]
        stored: bool,
    },
    /// Check an archive, a folder of archives or a texture store
    Verify {
        #[command(flatten)]
        at: At,
        /// Read the contents of every file too, if Nyxara knows the format
        #[arg(long = "deep")]
        contents: bool,
        /// Unpack every file too
        #[arg(long = "data")]
        unpack: bool,
    },
}

/// Tasks that save something from the game.
#[derive(Subcommand)]
enum Save {
    /// Save a file, or the files of an archive
    Extract {
        #[command(flatten)]
        at: At,
        /// Only files with such names: ? stands for any letter, * for any number of them
        #[arg(short = 'p', long = "pattern", value_name = "NAMES", default_value = "*")]
        names: String,
        /// The files of archives in it instead of those archives
        #[arg(short = 'r', long = "recursive")]
        inner: bool,
        /// The folder to save them in
        #[arg(short = 'o', long = "out", value_name = "FOLDER", default_value = "out")]
        to: PathBuf,
    },
    /// Get files out of an archive whose table of contents is damaged, by looking for what is compressed. No keys are needed
    Rescue {
        #[arg(value_name = "ARCHIVE")]
        archive: PathBuf,
        /// The folder to save them in. Without it they are only listed
        #[arg(short = 'o', long = "out", value_name = "FOLDER")]
        to: Option<PathBuf>,
        /// Also if the table of contents can be read
        #[arg(long = "any")]
        any: bool,
    },
    /// Convert files to common formats: models to glTF, textures to PNG or DDS, sounds to Opus or WAV, data to XML or JSON
    Convert(convert::Options),
    /// Save everything of one sort at once, with a list of it: films, game data, walking maps, heights, or what all vehicles are
    Collect(collect::Options),
    /// Prepare the world of the game for the map: places.rs says what it writes
    World {
        #[command(flatten)]
        game: Game,
        #[command(flatten)]
        to: To,
    },
    /// Answer questions from the input until it ends: serve.rs says which
    Serve(Game),
}

/// Tasks for many archives at once.
#[derive(Subcommand)]
enum Search {
    /// Read a game into its index: all files, archives and texts. What was read before stays, so it can be stopped at any time
    Index(package::Reading),
    /// Look something up in the index
    Search(package::Wanted),
    /// Find files by name in all archives of a folder, without an index
    Find {
        folder: PathBuf,
        name: String,
    },
    /// Find files by their contents
    Grep {
        /// A folder or an archive
        place: PathBuf,
        text: String,
        /// Leave out files with more megabytes
        #[arg(long = "max-mb", value_name = "MB", default_value = "64")]
        largest: u64,
        /// Large and small letters are the same
        #[arg(short = 'i', long = "ignore-case")]
        any_case: bool,
    },
    /// List what is different between two versions of the game or of an archive
    Diff {
        before: PathBuf,
        after: PathBuf,
        /// Also list the installed mods whose files are different now: in this folder, or the usual one if none is given
        #[arg(long = "mods", value_name = "FOLDER")]
        with_mods: Option<Option<PathBuf>>,
        /// Write it to this Markdown file too
        #[arg(long = "changelog", value_name = "FILE")]
        page: Option<PathBuf>,
    },
}

/// Where to write what a task makes.
#[derive(Args)]
struct To {
    #[arg(short = 'o', long = "out", value_name = "PLACE")]
    place: PathBuf,
}

/// Tasks that write a changed copy of an archive.
#[derive(Subcommand)]
enum Write {
    /// Write a copy of an archive in which a file has new contents
    Replace {
        /// The file in the archive
        #[command(flatten)]
        at: At,
        /// Its new contents
        with: PathBuf,
        #[command(flatten)]
        to: To,
    },
    /// Write a copy of an archive with one more file
    Add {
        #[command(flatten)]
        at: At,
        /// Its name in the archive, with its ending
        name: String,
        with: PathBuf,
        #[command(flatten)]
        to: To,
    },
    /// Write a copy of an archive with all files of a folder in it, by the names `extract` gives them
    Repack {
        #[command(flatten)]
        at: At,
        folder: PathBuf,
        #[command(flatten)]
        to: To,
    },
}

#[derive(Subcommand)]
enum List {
    /// Show how many files have a known name
    Stats {
        #[command(flatten)]
        game: Game,
        /// Show which archives and types have the most files without one
        #[arg(long = "unnamed")]
        missing: bool,
    },
    /// Find names in the game's files and add those that are names of its files
    Build {
        #[command(flatten)]
        game: Game,
        /// Look into this file too, such as a list of names made elsewhere
        #[arg(long = "add", value_name = "FILE")]
        lists: Vec<PathBuf>,
        /// Do not try names made up from known ones, which takes long
        #[arg(long = "light")]
        no_guesses: bool,
        /// Do not look into archives
        #[arg(long = "no-scan")]
        no_archives: bool,
        /// Do not look into files with more megabytes
        #[arg(long = "max-mb", value_name = "MB", default_value = "32")]
        largest: u64,
    },
    /// Find names for the short hashes inside files: fields of game data, parameters of effects, labels, sounds. They are
    /// kept in words.txt beside the list of file names
    Words {
        #[command(flatten)]
        game: Game,
        /// A list that somebody else made, in any form. It is only used where nothing in the game has a name
        #[arg(long = "add", value_name = "FILE")]
        lists: Vec<PathBuf>,
        /// Do not try names made up from known ones
        #[arg(long = "light")]
        no_guesses: bool,
        /// Do not look into files with more megabytes
        #[arg(long = "max-mb", value_name = "MB", default_value = "32")]
        largest: u64,
    },
}

/// The folder of the game.
#[derive(Args)]
struct Game {
    #[arg(id = "game", value_name = "GAME")]
    folder: PathBuf,
}

/// The folder of the installed mods.
#[derive(Args)]
struct Installed {
    /// The mods folder. Without it: the usual one of what the game runs with
    #[arg(id = "mods", long = "mods", value_name = "FOLDER")]
    folder: Option<PathBuf>,
}

impl Installed {
    fn root(self) -> Result<PathBuf> {
        self.folder.map_or_else(mods::default_root, Ok)
    }
}

/// Tasks for the mods that are installed, all of which need to know where they are and what the game is.
#[derive(Args)]
struct Both {
    #[command(flatten)]
    game: Game,
    #[command(flatten)]
    installed: Installed,
}

#[derive(Subcommand)]
enum Mods {
    /// Make a folder of files a mod by writing its description
    Init(NewMod),
    /// Check a mod without changing anything
    Check {
        #[command(flatten)]
        game: Game,
        folder: PathBuf,
        /// Also say if the loader is missing in this mods folder
        #[arg(long = "mods", value_name = "FOLDER")]
        loader_in: Option<PathBuf>,
    },
    /// Rebuild the archives that the files in a folder belong to. They lie as in the game, common.rpf/data/x.txt, or
    /// as `convert` writes them, common.rpf/data/x.pso.xml
    Pack {
        #[command(flatten)]
        game: Game,
        folder: PathBuf,
        #[command(flatten)]
        to: To,
    },
    /// Put the loader into the mods folder. The game needs it to take changed archives
    Loader(Installed),
    /// List the installed mods in their order, and the files that several of them change: the last one wins
    List {
        /// The folder of the game: also say if it is another version than the one the mods were installed for
        #[arg(long = "game", value_name = "FOLDER")]
        for_game: Option<PathBuf>,
        #[command(flatten)]
        installed: Installed,
    },
    /// Install a mod, or a new version of it, and rebuild the archives it changes. If that fails, nothing is changed
    Install {
        #[command(flatten)]
        both: Both,
        folder: PathBuf,
        /// Even if it is for another version of the game
        #[arg(long = "force")]
        any_version: bool,
    },
    /// Remove a mod and rebuild the archives it changed
    Uninstall {
        #[command(flatten)]
        both: Both,
        name: String,
    },
    /// Move a mod to another place among the installed ones, from 1, and rebuild
    Order {
        #[command(flatten)]
        both: Both,
        name: String,
        place: usize,
    },
    /// Rebuild all changed archives, after an update of the game
    Redeploy(Both),
    /// Show which files of the changed archives the game has read, from the loader's log
    Reads(Both),
}

/// The description of a mod.
#[derive(Args)]
struct NewMod {
    folder: PathBuf,
    #[arg(long)]
    name: String,
    #[arg(long, default_value = "1.0")]
    version: String,
    #[arg(long, default_value = "", hide_default_value = true)]
    author: String,
    #[arg(long = "description", value_name = "TEXT", default_value = "", hide_default_value = true)]
    text: String,
    /// Where it wants to be among the installed mods, from 1. Without it: at the end
    #[arg(long = "order", value_name = "PLACE")]
    place: Option<u64>,
    /// The folder of the game
    #[arg(long = "game", value_name = "FOLDER")]
    for_game: Option<PathBuf>,
    /// The version of the game it is for. Without it: that of --game
    #[arg(long = "build", value_name = "VERSION")]
    for_build: Option<String>,
}

impl NewMod {
    fn write(self) -> Result<()> {
        let build = match (self.for_build, &self.for_game) {
            (Some(build), _) => build,
            (None, Some(game)) => mods::game_build(game)?,
            (None, None) => bail!("--build or --game has to say which version of the game the mod is for"),
        };
        let mut about = serde_json::json!({ "name": self.name, "version": self.version, "author": self.author, "description": self.text, "build": build });
        if let Some(place) = self.place {
            about["order"] = place.into();
        }
        mods::init(&self.folder, about, self.for_game.as_deref())
    }
}

/// Whether this is a texture store, which can be read without the game's program.
fn is_store(path: &str) -> bool {
    let file = Path::new(path);
    file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("ttpf")) && file.is_file()
}

impl Common {
    /// The start of every task: reads the game's program, looked for from `place` on, the names and the plugins.
    fn begin(self, place: &Path) -> Result<Ctx> {
        let program = self.program.map_or_else(|| Exe::find(place), Ok)?;
        let mut ctx = Ctx::new(Exe::load(&program)?);
        ctx.program = program;
        Self::finish(ctx, self.list, self.json)
    }

    /// The same for a task that can do without the game's program.
    fn begin_without(self) -> Result<Ctx> {
        Self::finish(Ctx::new(Exe::empty()), self.list, self.json)
    }

    fn finish(mut ctx: Ctx, list: Option<PathBuf>, json: bool) -> Result<Ctx> {
        ctx.names = Names::load(list.or_else(Names::default_path))?;
        if let Some(list) = &ctx.names.path { ctx.short = Short::load(&Short::beside(list))?; }
        ctx.json = json;
        ctx.load_plugins();
        Ok(ctx)
    }

    /// For a task with a path into an archive.
    fn begin_at(self, at: &At) -> Result<Ctx> {
        self.begin(&split(&at.path)?.0)
    }
}

pub fn run(line: Vec<OsString>) -> Result<()> {
    let Line { common, task } = Line::parse_from(line);
    if let Some(layer) = common.layer {
        mods::set_layer(layer);
    }
    // only one task makes the list
    let makes_list = matches!(task, Task::Names(List::Build { .. }));
    if let Some(list) = common.list.as_ref().filter(|list| !makes_list && !list.is_file()) {
        bail!("the list of names {} is not there; `names build` makes one", list.display());
    }
    match task {
        Task::Show(task) => show(common, task),
        Task::Save(task) => save(common, task),
        Task::Search(task) => search(common, task),
        Task::Write(task) => write(common, task),
        Task::Names(List::Stats { game, missing }) => {
            let ctx = common.begin(&game.folder)?;
            if missing { naming::unnamed(&ctx, &game.folder) } else { naming::named(&ctx, &game.folder) }
        }
        Task::Names(List::Build { game, lists, no_guesses, no_archives, largest }) => {
            let effort = naming::Effort { largest: largest << 20, archives: !no_archives, make_up: !no_guesses, lists };
            naming::build(common.begin(&game.folder)?, &game.folder, &effort)
        }
        Task::Names(List::Words { game, lists, no_guesses, largest }) => {
            words::build(&common.begin(&game.folder)?, &game.folder, &words::Effort { largest: largest << 20, make_up: !no_guesses, lists })
        }
        Task::Mod(task) => change_mods(common, task),
    }
}

fn show(common: Common, task: Show) -> Result<()> {
    match task {
        Show::Info(at) => listing::info(&common.begin_at(&at)?, &at.path),
        Show::Inspect(at) if common.program.is_none() && Exe::find(Path::new(&at.path)).is_err() => listing::inspect(&common.begin_without()?, &at.path),
        Show::Inspect(at) => listing::inspect(&common.begin_at(&at)?, &at.path),
        Show::Ls { at, look } => listing::list(&common.begin_at(&at)?, &at.path, &look),
        Show::Catalog(at) => listing::catalog(&common.begin_at(&at)?, &at.path),
        Show::Toc(at) => listing::table(&common.begin_at(&at)?, &at.path),
        Show::Texts(at) => listing::texts(&common.begin_at(&at)?, &at.path),
        Show::Strings { at, least } => listing::strings(&common.begin_at(&at)?, &at.path, least),
        Show::Cat { at, stored } => listing::contents(&common.begin_at(&at)?, &at.path, stored),
        Show::Verify { at, .. } if is_store(&at.path) => listing::verify_store(&at.path, &ttpf::verify(Path::new(&at.path))?, common.json),
        Show::Verify { at, contents, unpack } => {
            let folder = Path::new(&at.path);
            let ctx = if folder.is_dir() { common.begin(folder) } else { common.begin_at(&at) };
            listing::verify(&ctx?, &at.path, unpack, contents)
        }
    }
}

fn save(common: Common, task: Save) -> Result<()> {
    match task {
        Save::Extract { at, names, inner, to } => listing::extract(&common.begin_at(&at)?, &at.path, &to, &names, inner),
        Save::Rescue { archive, to, any } => {
            let alone = common.program.is_none() && Exe::find(&archive).is_err();
            let ctx = if alone { common.begin_without() } else { common.begin(&archive) };
            listing::rescue(&ctx?, &archive, to.as_deref(), any)
        }
        Save::Convert(options) => {
            surface::usually_worn(f32::from(options.worn) / 100.0);
            let file = split(&options.path)?.0;
            // a store needs no keys, but the game's textures have names if the game is there
            let alone = common.program.is_none() && is_store(&file.to_string_lossy()) && Exe::find(&file).is_err();
            let ctx = if alone { common.begin_without() } else { common.begin(&file) };
            convert::run(&ctx?, &options)
        }
        Save::Collect(options) => collect::run(&common.begin(&options.place)?, &options),
        Save::World { game, to } => places::build(&common.begin(&game.folder)?, &game.folder, &to.place),
        Save::Serve(game) => serve::serve(&common.begin(&game.folder)?, &game.folder),
    }
}

fn search(common: Common, task: Search) -> Result<()> {
    match task {
        Search::Find { folder, name } => package::find(&common.begin(&folder)?, &folder, &name),
        Search::Index(reading) => package::index(&common.begin(reading.game())?, reading),
        Search::Search(wanted) => package::search(&common.begin_without()?, wanted),
        Search::Grep { place, text, largest, any_case } => package::grep(&common.begin(&place)?, &place, &text, any_case, largest << 20),
        Search::Diff { before, after, with_mods, page } => {
            let old = common.begin(&before)?;
            // the new version has keys and types of its own
            let program = Exe::find(&after).unwrap_or_else(|_| old.program.clone());
            let mut new = Ctx::new(Exe::load(&program)?);
            new.names = Names::load(old.names.path.clone())?;
            let root = with_mods.map(|folder| Installed { folder }.root()).transpose()?;
            package::compare([(&old, &before), (&new, &after)], page.as_deref(), root.as_deref())
        }
    }
}

fn write(common: Common, task: Write) -> Result<()> {
    match task {
        Write::Replace { at, with, to } => edit::replace(&common.begin_at(&at)?, &at.path, &with, &to.place),
        Write::Add { at, name, with, to } => edit::add(&common.begin_at(&at)?, &at.path, &name, &with, &to.place),
        Write::Repack { at, folder, to } => edit::repack(&common.begin_at(&at)?, &at.path, &folder, &to.place),
    }
}

fn change_mods(common: Common, task: Mods) -> Result<()> {
    let installed = |both: Both, common: Common| -> Result<(Ctx, PathBuf, PathBuf)> { Ok((common.begin(&both.game.folder)?, both.game.folder, both.installed.root()?)) };
    match task {
        Mods::Init(new) => new.write(),
        Mods::Loader(installed) => mods::loader(&installed.root()?),
        Mods::List { for_game, installed } => {
            // this needs neither keys nor names, only the endings of the plugins' files
            let mut ctx = Ctx::new(Exe::empty());
            ctx.json = common.json;
            ctx.load_plugins();
            mods::list(&ctx, &installed.root()?, for_game.as_deref())
        }
        Mods::Check { game, folder, loader_in } => pack::check(&common.begin(&game.folder)?, &game.folder, &folder, loader_in.as_deref()),
        Mods::Pack { game, folder, to } => pack::pack(&common.begin(&game.folder)?, &game.folder, &folder, &to.place),
        Mods::Install { both, folder, any_version } => {
            let (ctx, game, root) = installed(both, common)?;
            mods::install(&ctx, &game, &root, &folder, any_version)
        }
        Mods::Uninstall { both, name } => {
            let (ctx, game, root) = installed(both, common)?;
            mods::uninstall(&ctx, &game, &root, &name)
        }
        Mods::Order { both, name, place } => {
            let (ctx, game, root) = installed(both, common)?;
            mods::order(&ctx, &game, &root, &name, place)
        }
        Mods::Redeploy(both) => {
            let (ctx, game, root) = installed(both, common)?;
            mods::redeploy(&ctx, &game, &root)
        }
        Mods::Reads(both) => {
            let (ctx, game, root) = installed(both, common)?;
            mods::reads(&ctx, &game, &root)
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use nyxara_engine::commands::*;

    /// What the app and scripts give the engine.
    #[test]
    fn arguments_make_sense() {
        Line::command().debug_assert();
        for line in [
            "info a.rpf", "inspect a.rpf", "rescue a.rpf", "rescue a.rpf -o x --any", "ls a.rpf -r -l", "ls a.rpf --recursive --long", "catalog a.rpf", "texts a.rpf", "strings a.rpf/b --min 4", "toc a.rpf", "cat a.rpf/b --raw", "extract a.rpf -o x -p *.txt -r",
            "find . *.ytd", "index .", "index . levels.rpf --index x.db --again --without m --first f.txt", "search . a|b --archive levels --limit 5 --pretty", "search . money --texts", "list a.rpf --limit 20 --pretty", "grep . text -i --max-mb 5", "diff a b --changelog c.md --mods", "diff a b --mods m", "replace a.rpf/b c -o d.rpf", "add a.rpf b c --out d.rpf", "repack a.rpf b -o d.rpf",
            "verify a.rpf --data --deep", "names build . --light", "names build . --no-scan --max-mb 5 --add x --add y", "names stats . --unnamed", "names words . --add x --light", "world . --out x", "--json --exe g.exe --names n.txt serve .",
            "mod pack . m -o x", "mod check . m --mods x", "mod init m --name=N --version=1.0 --author=A --game .", "mod init m --name N --build 5 --order 2 --description D", "mod install . m --mods x --force",
            "mod loader --mods x", "mod uninstall --mods x -- . -name", "mod list --mods x --game .", "mod reads .", "mod redeploy . --mods x", "mod order . name 2", "--layer vodka mod loader",
        ] {
            if let Err(error) = Line::try_parse_from(std::iter::once("nyxara").chain(line.split(' '))) {
                panic!("{line}: {error}");
            }
        }
        let line = Line::try_parse_from(["nyxara", "--json", "convert", "a.rpf/b", "--worn", "20"]).unwrap();
        assert!(line.common.json && matches!(line.task, Task::Save(Save::Convert(options)) if options.worn == 20 && options.out == Path::new("out")));
        for line in [&["convert", "a.rpf", "--worn", "101"][..], &["mod", "init", "m"], &["replace", "a.rpf/b", "c"], &["ls"]] {
            assert!(Line::try_parse_from(std::iter::once("nyxara").chain(line.iter().copied())).is_err());
        }
    }
}
