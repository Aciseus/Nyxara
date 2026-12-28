//! What Settings can change.

use nyxara_core::error::{bail, Result};
use nyxara_manager::app::App;
use nyxara_manager::disk;
use nyxara_manager::session::LAUNCH_FLAGS;
use nyxara_manager::words::LANGUAGES;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::Arc;

enum Choice {
    Switch(bool),
    /// The usual one, and all of them.
    One(&'static str, &'static [&'static str]),
    Text(&'static str, fn(&str) -> bool),
}
use Choice::{One, Switch, Text};

static LOOK: &[(&str, Choice)] = &[
    ("theme", One("bw", &["bw", "day", "black", "vice", "sunset", "ocean", "lagoon", "forest", "crimson", "lavender", "gold", "slate", "custom"])),
    ("accent", Text("#7c9cff", |text| pattern!(r"(?i)^#[0-9a-f]{6}$").is_match(text))),
    ("text", One("Normal", &["Small", "Normal", "Large"])), ("size", One("Comfortable", &["Comfortable", "Compact"])),
    ("glow", Switch(true)), ("art", Switch(true)), ("smooth", Switch(true)), ("mot", Switch(false)), ("lang", One("English", &LANGUAGES)), ("boot", Switch(false)),
    ("tray", Switch(true)), ("disc", Switch(true)), ("agreed", Switch(false)), ("hw", Switch(true)), ("thr", One("4", &["2", "4", "8", "16"])),
    ("mem", One("2 GB", &["1 GB", "2 GB", "4 GB", "8 GB"])), ("tex", One("Medium", &["Low", "Medium", "High"])), ("chk", Switch(true)), ("sort", Switch(true)),
    ("upd", One("Ask me", &["Automatic", "Ask me", "Never"])), ("dls", One("3", &["1", "3", "5"])), ("cap", One("No limit", &["No limit", "10 MB/s", "50 MB/s"])),
    ("arch", Switch(false)), ("pop", Switch(true)), ("tpos", One("Bottom right", &["Bottom right", "Bottom left", "Top right"])),
    ("tlen", One("Normal", &["Short", "Normal", "Long"])), ("snd", Switch(false)), ("name", Switch(false)),
    ("who", Text("", |text| text.chars().count() <= 40 && !text.chars().any(char::is_control))), ("chan", One("Stable", &["Stable", "Preview"])),
    ("close", Switch(false)),
];
const CONSOLES: [(&str, &str); 3] = [("Automatic", "auto"), ("Series S", "series-s"), ("Series X", "series-x")];
const FLAGS: [(&str, &str); 3] = [("border", "borderless"), ("windowed", "windowed"), ("eye", "nobattleye")];

impl Choice {
    fn usual(&self) -> Value {
        match self { Switch(on) => json!(on), One(text, _) | Text(text, _) => json!(text) }
    }

    fn fits(&self, value: &Value) -> bool {
        match self {
            Switch(_) => value.is_boolean(),
            One(_, all) => value.as_str().is_some_and(|text| all.contains(&text)),
            Text(_, right) => value.as_str().is_some_and(right),
        }
    }
}

impl App {
    /// How the user wants something, or how it usually is.
    fn option(&self, key: &str) -> Value {
        let Some((_, choice)) = LOOK.iter().find(|(name, _)| *name == key) else { return Value::Null };
        self.manager.settings().look.get(key).filter(|value| choice.fits(value)).cloned().unwrap_or_else(|| choice.usual())
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.option(key) == true
    }

    pub fn chosen(&self, key: &str) -> String {
        self.option(key).as_str().unwrap_or("").into()
    }

    pub(super) fn options(&self) -> Value {
        let mine = self.manager.settings();
        let mut all: Map<String, Value> = LOOK.iter().map(|(key, _)| (key.to_string(), self.option(key))).collect();
        for (key, flag) in FLAGS { all.insert(key.into(), json!(mine.launch_flags.iter().any(|one| one == flag))); }
        let console = CONSOLES.iter().find(|(_, key)| *key == mine.console).map_or("Automatic", |(name, _)| name);
        all.extend([("auto", json!(mine.auto_install)), ("away", json!(mine.purge_on_exit)), ("hold", json!(mine.hold_back_scripts_on_update)), ("saves", json!(mine.separate_saves)),
                    ("keep", json!(mine.exe_backups.to_string())), ("console", json!(console))].map(|(key, value)| (key.to_string(), value)));
        Value::Object(all)
    }

    pub fn set_options(self: &Arc<Self>, changes: Map<String, Value>) -> Result<()> {
        for (key, value) in &changes {                   // all of them are looked at before the first one is used
            let fits = match (key.as_str(), LOOK.iter().find(|(name, _)| name == key)) {
                (_, Some((_, choice))) => choice.fits(value),
                ("border" | "windowed" | "eye" | "auto" | "away" | "hold" | "saves", _) => value.is_boolean(),
                ("keep", _) => value.as_str().is_some_and(|text| ["5", "10", "20"].contains(&text)),
                ("console", _) => value.as_str().is_some_and(|text| CONSOLES.iter().any(|(name, _)| *name == text)),
                _ => bail!("There is no setting called {key}"),
            };
            if !fits {
                bail!("{value} is not a choice for {key}");
            }
        }
        {
            let _only = self.manager.alone();
            self.manager.change(|mine| for (key, value) in &changes {
                let (on, text) = (value == true, value.as_str().unwrap_or(""));
                match key.as_str() {
                    "border" | "windowed" | "eye" => {
                        let flag = FLAGS.iter().find(|(name, _)| name == key).map_or("", |(_, flag)| flag);
                        mine.launch_flags.retain(|name| name != flag && LAUNCH_FLAGS.iter().any(|(known, _)| known == name));
                        if on { mine.launch_flags.push(flag.into()); }
                    }
                    "auto" => mine.auto_install = on,
                    "away" => mine.purge_on_exit = on,
                    "hold" => mine.hold_back_scripts_on_update = on,
                    "saves" => mine.separate_saves = on && !mine.saves_dir.is_empty(),
                    "keep" => mine.exe_backups = text.parse().unwrap_or(5),
                    "console" => mine.console = CONSOLES.iter().find(|(name, _)| *name == text).map_or("auto", |(_, key)| key).into(),
                    _ => { mine.look.insert(key.clone(), value.clone()); }
                }
            })?;
        }
        if let Some(on) = changes.get("boot") { self.host.autostart(on == true)?; }
        if changes.contains_key("hw") { self.toast("Used the next time you open Nyxara", "", "ok"); }
        if changes.get("arch") == Some(&json!(false)) { let _ = disk::remove_tree(self.manager.paths.root.join("downloads")); }
        self.push();
        Ok(())
    }

    pub fn usual_options(self: &Arc<Self>) -> Result<Value> {
        let mut all: Map<String, Value> = LOOK.iter().filter(|(key, _)| !["agreed", "who"].contains(key)).map(|(key, choice)| (key.to_string(), choice.usual())).collect();
        all.extend([("auto", json!(true)), ("border", json!(false)), ("windowed", json!(false)), ("eye", json!(false)), ("away", json!(false)), ("hold", json!(true)), ("keep", json!("5")),
                    ("console", json!("Automatic"))].map(|(key, value)| (key.to_string(), value)));
        Ok(Value::Object(all))
    }

    pub fn move_library(self: &Arc<Self>) -> Result<bool> {
        let Some(target) = self.host.folder("Where should Nyxara keep your mods?") else { return Ok(false) };
        {
            let _only = self.manager.alone();
            self.manager.move_staging(&target.join("Nyxara mods"))?;
        }
        self.push();
        Ok(true)
    }

    pub fn choose_saves(self: &Arc<Self>) -> Result<bool> {
        let Some(folder) = self.host.folder("Choose the folder with your save games") else { return Ok(false) };
        {
            let _only = self.manager.alone();
            self.manager.choose_saves(&folder)?;
        }
        self.push();
        Ok(true)
    }

    pub fn choose_downloads(self: &Arc<Self>) -> Result<bool> {
        let Some(folder) = self.host.folder("Where does your browser save files?") else { return Ok(false) };
        self.manager.change(|mine| mine.downloads_dir = folder.to_string_lossy().into_owned())?;
        self.push();
        Ok(true)
    }

    pub(super) fn downloads_folder(&self) -> std::path::PathBuf {
        let mine = self.manager.settings();
        if mine.downloads_dir.is_empty() { self.host.downloads() } else { Path::new(&mine.downloads_dir).into() }
    }
}
