//! Everything the window can ask for, without a window: `cargo run -p nyxara-manager --example ask -- <data folder> < calls.txt`.
//!
//! Each line is `["name", {"argument": value}]`, and each answer is a line `{"ok": …}` or `{"error": "…"}`. A line `"live/…"` asks for a
//! piece of the game and is answered with its size and fingerprint. After `{"pick": "path"}` every dialog answers with that path, and
//! `{"wait": "done"}` is answered with the next news of that name; `"on": false` in it waits for one that says so.

use nyxara_core::error::Result;
use nyxara_manager::app::{App, Host, Kinds};
use nyxara_manager::manager::Manager;
use nyxara_manager::util;
use serde_json::{json, Map, Value};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Nobody;

static PICK: Mutex<Option<PathBuf>> = Mutex::new(None);

fn picked() -> Option<PathBuf> {
    PICK.lock().unwrap().clone()
}

impl Host for Nobody {
    fn files(&self, _: &str, _: Kinds, _: bool) -> Vec<PathBuf> {
        picked().into_iter().collect()
    }
    fn folder(&self, _: &str) -> Option<PathBuf> {
        picked()
    }
    fn save(&self, _: &str, name: &str, _: Kinds) -> Option<PathBuf> {
        Some(picked()?.join(name))
    }
    fn fetch(&self, _: &str, _: &Path, _: &dyn Fn(u64, u64, f64), _: &dyn Fn() -> bool) -> Result<PathBuf> {
        nyxara_core::error::bail!("There is no browser here.")
    }
    fn copy(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn open(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn window(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn autostart(&self, _: bool) -> Result<()> {
        Ok(())
    }
    fn downloads(&self) -> PathBuf {
        util::home().join("Downloads")
    }
    fn program(&self) -> Option<PathBuf> {
        None
    }
}

fn main() -> Result<()> {
    let folder = std::env::args_os().nth(1).expect("the data folder");
    let (tell, news) = channel();
    let app = App::new(Manager::open(folder.into())?, Arc::new(Nobody), move |name, data| { let _ = tell.send((name.to_string(), data)); });
    app.awake.set();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() { continue; }
        let answer = match serde_json::from_str::<Value>(&line)? {
            Value::String(address) => app.answer(&address).map(|(data, kind)| json!([kind, data.len(), util::sha256(data)])),
            asked if asked["pick"].is_string() => Ok(json!(*PICK.lock().unwrap() = asked["pick"].as_str().filter(|path| !path.is_empty()).map(PathBuf::from))),
            asked if asked["wait"].is_string() => loop {
                match news.recv_timeout(Duration::from_secs(30)) {
                    Ok((name, data)) if asked["wait"] == name && asked["state"].as_str().is_none_or(|state| data["state"] == state) && asked["on"].as_bool().is_none_or(|on| data["on"] == on) => break Ok(data),
                    Ok(_) => {}
                    Err(_) => break Err(nyxara_core::error::anyhow!("That did not happen.")),
                }
            },
            asked => app.call(asked[0].as_str().unwrap_or(""), asked[1].as_object().unwrap_or(&Map::new())),
        };
        println!("{}", answer.map_or_else(|error| json!({"error": error.to_string()}), |answer| json!({"ok": answer})));
    }
    app.close();
    Ok(())
}
