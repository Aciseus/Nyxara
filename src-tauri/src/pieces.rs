//! `nyxara://…`: pictures of mods and pieces of the game, straight as bytes and not through a call. `App::answer` says what may be had.

use crate::frame::MAIN;
use nyxara_manager::app::App;
use std::sync::Arc;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, UriSchemeContext, UriSchemeResponder, Wry};

fn said(status: StatusCode) -> Response<Vec<u8>> {
    let mut answer = Response::new(Vec::new());
    *answer.status_mut() = status;
    answer
}

/// The first and last byte that a player asks for with `Range: bytes=…`, so that it can jump inside a sound.
fn stretch(asked: &str, size: usize) -> Option<(usize, usize)> {
    let (from, to) = asked.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (from, to) = match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(from), to) => (from, to.unwrap_or(last).min(last)),
        (Err(_), Ok(end)) => (size.saturating_sub(end), last),
        _ => return None,
    };
    (from <= to).then_some((from, to))
}

/// A background picture of Nyxara itself, when the user has put none beside the program.
fn own_picture(handle: &AppHandle, path: &str) -> Option<(Vec<u8>, String)> {
    let name = path.strip_prefix("/art/").filter(|name| name.chars().all(|letter| letter.is_ascii_alphanumeric()))?;
    ["png", "jpg"].iter().find_map(|ending| handle.asset_resolver().get(format!("assets/art/{name}.{ending}"))).map(|found| (found.bytes, found.mime_type))
}

fn answer(handle: &AppHandle, app: &App, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = request.uri().path();
    let Some((data, kind)) = app.answer(path).ok().map(|(data, kind)| (data, kind.to_string())).or_else(|| own_picture(handle, path)) else { return said(StatusCode::NOT_FOUND) };
    let part = request.headers().get(header::RANGE).and_then(|asked| stretch(asked.to_str().ok()?, data.len()));
    let mut answer = said(if part.is_some() { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK });
    let mut set = |name, value: &str| if let Ok(value) = value.parse() { answer.headers_mut().insert(name, value); };
    set(header::CONTENT_TYPE, &kind);
    set(header::CACHE_CONTROL, "no-store");
    set(header::ACCEPT_RANGES, "bytes");
    if let Some((from, to)) = part { set(header::CONTENT_RANGE, &format!("bytes {from}-{to}/{}", data.len())); }
    *answer.body_mut() = part.map_or_else(|| data.clone(), |(from, to)| data[from..=to].to_vec());
    answer
}

pub fn give(context: UriSchemeContext<'_, Wry>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let handle = context.app_handle().clone();
    let app = handle.state::<Arc<App>>().inner().clone();
    if context.webview_label() != MAIN || request.method() != "GET" || app.is_closing() {
        return responder.respond(said(StatusCode::FORBIDDEN));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut answer = answer(&handle, &app, &request);
        // only Nyxara's own page gets here, and it has another address than its pictures
        if let Some(page) = request.headers().get(header::ORIGIN) { answer.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, page.clone()); }
        responder.respond(answer);
    });
}

#[cfg(test)]
mod tests {
    use super::stretch;

    #[test]
    fn a_player_gets_the_part_it_asks_for() {
        assert_eq!(stretch("bytes=0-", 10), Some((0, 9)));
        assert_eq!(stretch("bytes=4-6", 10), Some((4, 6)));
        assert_eq!(stretch("bytes=4-600", 10), Some((4, 9)));
        assert_eq!(stretch("bytes=-3", 10), Some((7, 9)));
        for wrong in ["bytes=9-4", "bytes=x-y", "items=0-1", "bytes=12-"] { assert_eq!(stretch(wrong, 10), None, "{wrong}"); }
        assert_eq!(stretch("bytes=0-", 0), None);
    }
}
