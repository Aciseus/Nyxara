//! The commands of the page. They come from the one list in `nyxara_manager`, and each runs beside the window.

use crate::frame::{Frame, Told};
use anyhow::Result;
use nyxara_manager::app::App;
use serde_json::Value;
use std::sync::Arc;
use tauri::ipc::{Channel, Invoke};
use tauri::{State, Wry};

/// Does something in a thread that may wait. An error arrives in the page as its sentence.
async fn beside(app: Arc<App>, name: &'static str, work: impl FnOnce(&Arc<App>) -> Result<Value> + Send + 'static) -> Result<Value, String> {
    let asks = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || work(&asks)).await;
    done.map_err(anyhow::Error::from).and_then(|done| done).map_err(|error| {
        app.manager.warn(&format!("{name}: {error}"));
        error.to_string()
    })
}

/// The page is there, and hears from now on what happens.
#[tauri::command]
pub fn listen(frame: State<'_, Arc<Frame>>, news: Channel<Told>) {
    frame.listen(news);
}

/// Something went wrong in the page itself.
#[tauri::command]
pub fn complain(app: State<'_, Arc<App>>, text: String) {
    app.manager.warn(&text.chars().take(2000).collect::<String>());
}

macro_rules! commands {
    ($($name:ident($($arg:ident: $kind:ty),*);)*) => {
        $(#[tauri::command(rename_all = "snake_case")]
        pub async fn $name(app: State<'_, Arc<App>>, $($arg: $kind),*) -> Result<Value, String> {
            beside(app.inner().clone(), stringify!($name), move |app| Ok(serde_json::to_value(app.$name($($arg),*)?)?)).await
        })*

        pub fn all() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![listen, complain, $($name),*]
        }
    };
}

nyxara_manager::every_command!(commands);
