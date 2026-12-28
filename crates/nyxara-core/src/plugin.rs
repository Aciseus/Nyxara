//! Plugins: programs of the player's that turn a kind of game file into another file and back, for kinds
//! that Nyxara does not know or to do it differently. They lie in the folder `plugins` in Nyxara's folder
//! for data (or the one in NYXARA_PLUGINS) and come before what Nyxara does by itself.
//!
//! A plugin is a `.json` file that names the commands:
//!
//! ```json
//! { "name": "model to obj", "match": "*.zdr", "magic": "", "ext": "obj",
//!   "convert": ["python", "to_obj.py"], "back": ["python", "from_obj.py"] }
//! ```
//!
//! It is for files whose name fits `match` and that start with `magic`, written in hex; one of the two can
//! be empty. The commands run in the plugin's folder. `convert` gets the game's file as its input and
//! writes what it makes of it to its output. `back`, which may be missing, gets the changed file and
//! writes the game's; it finds the old one at the path in NYXARA_ORIGINAL. NYXARA_ENTRY is the file's name.
//!
//! Or it is a `.py` file that has `MATCH`, `EXT` and perhaps `MAGIC` (bytes), a function
//! `convert(name, data)` and perhaps `back(name, original, data)`, each of which returns bytes. Such a file
//! is only read, not run, until there is something to convert. Any other `.py` file is left alone.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::names::fits;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs a plugin that is a Python file.
const RUNNER: &str = include_str!("hook.py");

pub struct Plugin {
    pub name: String,
    /// The ending of the files it makes, without a dot.
    pub ext: String,
    folder: PathBuf,
    pattern: String,
    magic: Vec<u8>,
    convert: Vec<String>,
    back: Vec<String>,
}

impl Plugin {
    /// Whether it is for the game's file `name` with these contents.
    pub fn handles(&self, name: &str, contents: &[u8]) -> bool {
        contents.starts_with(&self.magic) && (self.pattern.is_empty() || fits(&self.pattern, name))
    }

    /// What it makes of the game's file `name`.
    pub fn convert(&self, name: &str, contents: &[u8]) -> Result<Vec<u8>> {
        self.run(&self.convert, name, contents, None)
    }

    /// The game's file `name` made from the changed `file`; None if the plugin cannot do that.
    pub fn back(&self, name: &str, original: &[u8], file: &[u8]) -> Option<Result<Vec<u8>>> {
        if self.back.is_empty() {
            return None;
        }
        let kept = std::env::temp_dir().join(format!("nyxara-{}-{:016x}", std::process::id(), nyxara_core::hash::name64(name)));
        let made = std::fs::write(&kept, original).with_context(|| format!("writing {}", kept.display())).and_then(|()| self.run(&self.back, name, file, Some(&kept)));
        let _ = std::fs::remove_file(&kept);
        Some(made)
    }

    fn run(&self, command: &[String], name: &str, input: &[u8], original: Option<&Path>) -> Result<Vec<u8>> {
        let variables = [("NYXARA_ENTRY", Some(Path::new(name))), ("NYXARA_ORIGINAL", original)];
        run(&self.folder, command, input, &variables).with_context(|| format!("the plugin {}", self.name))
    }

    /// The plugin that `said` describes, in the file `path`.
    fn new(path: &Path, said: &Value) -> Result<Plugin> {
        let text = |key: &str| said[key].as_str().unwrap_or_default().to_string();
        let list = |key: &str| said[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        let hex: Option<Vec<u8>> = text("magic").as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok().filter(|pair| pair.len() == 2)?, 16).ok()).collect();
        let plugin = Plugin {
            name: text("name"),
            ext: text("ext"),
            folder: path.parent().unwrap_or(Path::new("")).to_path_buf(),
            pattern: text("match"),
            magic: hex.context("magic has to be bytes in hex")?,
            convert: list("convert"),
            back: list("back"),
        };
        ensure!(!plugin.name.is_empty() && !plugin.convert.is_empty(), "it needs a name and a command to convert with");
        ensure!(!plugin.pattern.is_empty() || !plugin.magic.is_empty(), "it needs match or magic, to know which files it is for");
        ensure!(!plugin.ext.is_empty() && !plugin.ext.contains(['.', '/', '\\']), "ext has to be an ending without a dot, such as obj");
        Ok(plugin)
    }
}

/// Runs a command in `folder` and returns its output. What it says on the error output is passed on.
fn run(folder: &Path, command: &[String], input: &[u8], variables: &[(&str, Option<&Path>)]) -> Result<Vec<u8>> {
    let (program, arguments) = command.split_first().context("no command")?;
    let variables = variables.iter().filter_map(|(key, value)| Some((key, (*value)?)));
    let mut child = Command::new(program).args(arguments).envs(variables).current_dir(if folder.as_os_str().is_empty() { Path::new(".") } else { folder })
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().with_context(|| format!("{program} does not start"))?;
    let mut pipe = child.stdin.take().context("no input")?;
    // written on the side: a program that writes before it has read everything would wait forever otherwise
    let output = std::thread::scope(|scope| {
        scope.spawn(move || pipe.write_all(input));
        child.wait_with_output()
    })?;
    let said = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "{program} stopped with {}: {}", output.status, said.trim());
    eprint!("{said}");
    Ok(output.stdout)
}

/// The Python on this computer, if there is one.
fn python() -> Option<&'static str> {
    static FOUND: std::sync::LazyLock<Option<&str>> = std::sync::LazyLock::new(|| {
        let works = |name: &&str| Command::new(name).args(["-c", "import ast"]).stdin(Stdio::null()).output().is_ok_and(|output| output.status.success());
        let found = ["python", "python3", "py"].into_iter().find(works);
        if found.is_none() {
            eprintln!("nyxara: the plugins that are Python files need Python, which is not installed");
        }
        found
    });
    *FOUND
}

/// The plugin in a Python file, if it is one.
fn from_python(path: &Path) -> Result<Option<Plugin>> {
    let Some(python) = python() else { return Ok(None) };
    let path = std::path::absolute(path)?;
    let task = |task: &str| [python, "-c", RUNNER, &path.to_string_lossy(), task].map(str::to_string).to_vec();
    let answer = run(path.parent().unwrap_or(Path::new("")), &task("describe"), &[], &[])?;
    let mut said: Value = serde_json::from_slice(&answer).context("an answer that is not JSON")?;
    if said["ext"].is_null() {
        return Ok(None);
    }
    said["name"] = path.file_stem().unwrap_or_default().to_string_lossy().into();
    said["convert"] = task("convert").into();
    said["back"] = if said["back"] == true { task("back").into() } else { Value::Null };
    Plugin::new(&path, &said).map(Some)
}

/// The plugins in `folder` by file name. One that cannot be used is left out, and it is said why.
pub fn load(folder: &Path) -> Vec<Plugin> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path()).filter(|path| path.is_file()).collect();
    files.sort_unstable();
    let read = |path: &PathBuf| match path.extension()?.to_str()? {
        "json" => Some(std::fs::read(path).map_err(Into::into).and_then(|text| Ok(serde_json::from_slice(&text)?)).and_then(|said| Plugin::new(path, &said))),
        "py" => from_python(path).transpose(),
        _ => None,
    };
    let checked = |path: &PathBuf| read(path)?.inspect_err(|error| eprintln!("nyxara: the plugin {} is left out: {error:#}", path.display())).ok();
    files.iter().filter_map(checked).collect()
}

#[cfg(test)]
mod tests {
    use nyxara_core::plugin::*;

    /// A folder with these files, which is deleted afterwards.
    fn with_files(name: &str, files: &[(&str, &str)], test: impl FnOnce(&Path, Vec<Plugin>)) {
        let folder = std::env::temp_dir().join(format!("nyxara-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (file, text) in files {
            std::fs::write(folder.join(file), text).unwrap();
        }
        test(&folder, load(&folder));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn plugins_that_name_commands() {
        let files = [
            ("a.json", r#"{ "name": "a", "match": "*.zdr", "magic": "4d5A", "ext": "obj", "convert": ["cmd", "/c", "more"] }"#),
            ("dot.json", r#"{ "name": "b", "match": "*", "ext": ".obj", "convert": ["x"] }"#),
            ("hex.json", r#"{ "name": "b", "magic": "4d5", "ext": "obj", "convert": ["x"] }"#),
            ("all.json", r#"{ "name": "b", "ext": "obj", "convert": ["x"] }"#),
            ("bad.json", "{"),
            ("notes.txt", "nothing"),
        ];
        with_files("commands", &files, |_, found| {
            let [plugin] = &found[..] else { panic!("{} plugins", found.len()) };
            assert_eq!((&plugin.name[..], &plugin.ext[..]), ("a", "obj"));
            assert!(plugin.handles("X.ZDR", b"MZ..") && !plugin.handles("x.zdr", b"M") && !plugin.handles("x.zft", b"MZ"));
            assert!(plugin.back("x.zdr", b"", b"").is_none());
            assert_eq!(plugin.convert("x.zdr", b"hello").unwrap().trim_ascii(), b"hello");
        });
    }

    #[test]
    fn plugins_that_are_python_files() {
        if python().is_none() {
            return;
        }
        let files = [
            ("json.py", "raise SystemExit('this must not run')"),
            ("no.py", "def convert(name, data): return data"),
            ("text.py", "MATCH = '*.t' + 'xt'\nEXT = 'x'\ndef convert(name, data): return data"),
            ("up.py", "open('ran', 'w').close()\nMATCH = '*.txt'\nEXT: str = 'up'\nMAGIC = b'a'\ndef convert(name, data):\n    print('hello')\n    return name.encode() + data.upper()\ndef back(name, original, data):\n    return original + data.lower()"),
            ("wrong.py", "MATCH = '*'\nEXT = 'x'\ndef convert(name, data): return 5"),
            ("zz.py", "this is no Python"),
        ];
        with_files("python", &files, |folder, found| {
            assert_eq!(found.iter().map(|plugin| &plugin.name[..]).collect::<Vec<_>>(), ["up", "wrong"]);
            assert!(!folder.join("ran").exists(), "a plugin ran before it had something to do");
            let [up, wrong] = &found[..] else { unreachable!() };
            assert!(up.handles("a.txt", b"abc") && !up.handles("a.txt", b"b"));
            assert_eq!(up.convert("n:", b"abc").unwrap(), b"n:ABC");
            assert_eq!(up.back("n", b"old ", b"NEW").unwrap().unwrap(), b"old new");
            assert!(folder.join("ran").exists() && wrong.back("n", b"", b"").is_none());
            assert!(format!("{:#}", wrong.convert("n", b"").unwrap_err()).contains("bytes, not int"));
        });
    }
}
