//! Nyxara from the command line: everything about mods that the window can do, for scripts.

use clap::{Parser, Subcommand};
use nyxara_core::error::{anyhow, Result};
use nyxara_manager::config;
use nyxara_manager::ingestion::Request;
use nyxara_manager::manager::Manager;
use nyxara_manager::profiles::Profile;
use nyxara_manager::records::Mod;
use nyxara_manager::resolver::{Issue, Level};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;

/// Nyxara, the mod manager for GTA VI on the PC. Without a command it opens its window.
#[derive(Parser)]
#[command(name = "Nyxara", version)]
struct Line {
    /// Another folder for Nyxara's data
    #[arg(long, value_name = "FOLDER")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Look for the game folder
    Detect,
    /// The game, its version and what is installed
    Status,
    /// Say where the game is
    SetGame { path: PathBuf },
    /// Change a setting; lists are written with commas
    Set { key: String, value: String },
    /// Remember what a clean game looks like
    Baseline,
    /// Compare the game with the clean one
    Verify,
    /// Add mods from archives or folders
    Add {
        #[arg(required = true)]
        source: Vec<PathBuf>,
    },
    /// The mods of the profile in their order
    List,
    /// Switch mods on
    Enable {
        #[arg(required = true)]
        mod_id: Vec<String>,
    },
    /// Switch mods off
    Disable {
        #[arg(required = true)]
        mod_id: Vec<String>,
    },
    /// Say that mods work with this version of the game
    Compat {
        #[arg(required = true)]
        mod_id: Vec<String>,
    },
    /// Remove mods from the library
    Remove {
        #[arg(required = true)]
        mod_id: Vec<String>,
    },
    /// Move a mod up (-1) or down (1) in the order
    Move {
        mod_id: String,
        #[arg(allow_hyphen_values = true)]
        delta: i64,
    },
    /// Put the mods in the order that they need
    Sort,
    /// Look for missing requirements and conflicts
    Check,
    /// Put the mods that are on into the game
    Deploy {
        /// Only say what would happen
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        force: bool,
    },
    /// Take all mods out of the game
    Purge,
    /// Look whether the game can start
    Preflight,
    /// Start the game with mods and wait until it ends
    Launch,
    /// Write a report with logs for someone who helps you
    Diag,
    /// Look for unfinished work and unknown files
    Doctor,
    /// Profiles: list, use, new, delete, export, import
    #[command(subcommand)]
    Profile(ProfileTask),
}

#[derive(Subcommand)]
enum ProfileTask {
    List,
    Use { name: String },
    Delete { name: String },
    New {
        name: String,
        /// The profile to start from
        #[arg(long = "from")]
        like: Option<String>,
    },
    Export { name: String, file: PathBuf },
    Import { file: PathBuf },
}

fn show(issues: &[Issue]) {
    for issue in issues {
        let who = if issue.id.is_empty() { String::new() } else { format!("{}: ", issue.id) };
        println!("  [{:5}] {who}{}", issue.level.name(), issue.message);
    }
}

fn short(hash: &str) -> &str {
    if hash.is_empty() { "-" } else { &hash[..hash.len().min(12)] }
}

/// A setting from its text, in the form that it has now.
fn as_before(now: &Value, text: &str) -> Result<Value> {
    Ok(match now {
        Value::Bool(_) => ["1", "true", "yes", "on"].contains(&text.to_lowercase().as_str()).into(),
        Value::Number(number) if number.is_f64() => text.parse::<f64>()?.into(),
        Value::Number(_) => text.parse::<i64>()?.into(),
        Value::Array(_) => if text.is_empty() { json!([]) } else { text.split(',').collect() },
        Value::Object(_) => serde_json::from_str(text)?,
        _ => text.into(),
    })
}

fn listed(profile: &Profile, mods: &nyxara_manager::manager::Mods) {
    for (number, entry) in profile.mods.iter().enumerate() {
        let Some(one) = mods.get(&entry.id) else { continue };
        let Mod { name, version, files, .. } = one;
        println!("{:2}. [{}] {:28} {name} v{version}  ({} files{})", number + 1, if entry.enabled { 'x' } else { ' ' }, entry.id, files.len(), if one.has_scripts { ", scripts" } else { "" });
    }
}

fn carry_out(mm: &Arc<Manager>, task: Task) -> Result<i32> {
    let each = |ids: Vec<String>, what: &dyn Fn(&str) -> Result<()>| ids.iter().try_for_each(|id| what(id));
    match task {
        Task::Detect => println!("{}", mm.detect_game()?.map_or("not found: use 'set-game <path>'".into(), |game| game.display().to_string())),
        Task::SetGame { path } => mm.set_game(&path)?,
        Task::Set { key, value } => {
            let mut all = serde_json::to_value(&*mm.settings())?;
            let now = all.get(&key).ok_or_else(|| anyhow!("There is no setting called {key}."))?;
            all[&key] = as_before(now, &value)?;
            let new: config::Settings = serde_json::from_value(all)?;
            mm.change(|mine| *mine = new)?;
        }
        Task::Status => {
            let (build, mine) = (mm.build(), mm.settings());
            println!("game: {}\nexe: {}  build: {} {}", if mine.game_dir.is_empty() { "-" } else { &mine.game_dir }, mine.exe_name, short(&build.hash), build.version);
            println!("baseline: {}  profile: {}  deployed files: {}", short(&mine.build_hash), mine.active_profile, mm.state.journal()?.len());
        }
        Task::Baseline => { mm.baseline()?; }
        Task::Verify => {
            let (bad, known) = (mm.verify()?, mm.settings().build_hash.clone());
            for (file, why) in &bad { println!("  {file}: {why}"); }
            if bad.is_empty() { println!("baseline OK"); } else { println!("{} difference(s)", bad.len()); }
            if !known.is_empty() && mm.build().hash != known { println!("BUILD CHANGED"); }
        }
        Task::Add { source } => for one in source { mm.add_mod(Request::new(&one))?; },
        Task::List => listed(&mm.active_profile()?, &mm.mods()?),
        Task::Enable { mod_id } => each(mod_id, &|id| mm.get_mod(id).and_then(|_| mm.set_enabled(id, true)))?,
        Task::Disable { mod_id } => each(mod_id, &|id| mm.get_mod(id).and_then(|_| mm.set_enabled(id, false)))?,
        Task::Compat { mod_id } => each(mod_id, &|id| mm.mark_compatible(id))?,
        Task::Remove { mod_id } => each(mod_id, &|id| mm.remove_mod(id))?,
        Task::Move { mod_id, delta } => mm.edit_profile(|profile| profile.shift(&mod_id, delta))?,
        Task::Sort => {
            mm.auto_sort()?;
            println!("sorted");
        }
        Task::Check => {
            let found = mm.resolve()?;
            show(&found.issues);
            for (key, ids) in &found.conflicts { println!("  conflict {}: {}", found.rels.get(key).unwrap_or(key), ids.join(" < ")); }
            let fine = found.issues.iter().all(|issue| issue.level != Level::Error);
            println!("{}", if fine { "OK" } else { "ERRORS FOUND" });
            return Ok(if fine { 0 } else { 2 });
        }
        Task::Deploy { dry_run: true, .. } => for step in mm.deployment_preview()? {
            println!("  {:24} {}  <- {}", step.action, step.destination, if step.source.is_empty() { step.id } else { step.source });
        },
        Task::Deploy { force, .. } => { mm.deploy(force)?; }
        Task::Purge => { mm.purge()?; }
        Task::Preflight => {
            let issues = mm.preflight()?;
            show(&issues);
            return Ok(if issues.iter().any(|issue| issue.level == Level::Error) { 2 } else { 0 });
        }
        Task::Launch => {
            let (ended, end) = channel();
            let _session = mm.launch(&[], |line| println!("  game| {line}"), move |how| { let _ = ended.send(how.code); })?;
            return Ok(if end.recv()? == 0 { 0 } else { 1 });
        }
        Task::Diag => println!("{}", mm.diagnostics("", &[])?.display()),
        Task::Doctor => {
            for note in mm.startup_check()? { println!("! {note}"); }
            for (file, why) in mm.integrity()? { println!("  deployed {file}: {why}"); }
            let unknown = mm.orphans()?;
            println!("{} unknown file(s) in game folder{}{}", unknown.len(), if unknown.is_empty() { "" } else { ": " }, unknown[..unknown.len().min(8)].join(", "));
        }
        Task::Profile(ProfileTask::List) => for name in mm.profiles.names() {
            println!("{}{name}", if name == mm.settings().active_profile { "* " } else { "  " });
        },
        Task::Profile(ProfileTask::Use { name }) => mm.switch_profile(&name)?,
        Task::Profile(ProfileTask::New { name, like }) => { mm.profiles.create(&name, like.as_deref())?; }
        Task::Profile(ProfileTask::Delete { name }) => mm.profiles.delete(&name)?,
        Task::Profile(ProfileTask::Export { name, file }) => mm.profiles.export(&name, &file, &mm.mods()?)?,
        Task::Profile(ProfileTask::Import { file }) => println!("imported as {}", mm.profiles.import(&file)?),
    }
    Ok(0)
}

/// Run a command. The result is the code that the program ends with: 1 after an error, 2 when a check found something.
pub fn run(arguments: impl IntoIterator<Item = OsString>) -> i32 {
    let line = match Line::try_parse_from(std::iter::once("Nyxara".into()).chain(arguments)) {
        Ok(line) => line,
        Err(help) => {
            let _ = help.print();
            return help.exit_code();
        }
    };
    let done = Manager::open(line.data_dir.unwrap_or_else(config::data_dir)).and_then(|mm| {
        mm.journal.listen(|kind, text| println!("{}", kind.shown(text)));
        carry_out(&mm, line.task)
    });
    done.unwrap_or_else(|error| {
        eprintln!("error: {error}");
        1
    })
}

#[cfg(test)]
mod tests {
    use nyxara_manager::cli::*;

    #[test]
    fn a_setting_keeps_its_form() {
        assert_eq!(as_before(&json!(true), "off").unwrap(), json!(false));
        assert_eq!(as_before(&json!(2.0), "3").unwrap(), json!(3.0));
        assert_eq!(as_before(&json!(["a"]), "x,y").unwrap(), json!(["x", "y"]));
        assert_eq!(as_before(&json!("a"), "7").unwrap(), json!("7"));
        assert!(as_before(&json!(5), "many").is_err());
    }

    #[test]
    fn the_lines_make_sense() {
        use clap::CommandFactory;
        Line::command().debug_assert();
        assert!(Line::try_parse_from(["Nyxara", "move", "one", "-1"]).is_ok() && Line::try_parse_from(["Nyxara", "add"]).is_err());
    }
}
