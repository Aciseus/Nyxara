//! One file from a mod site, fetched the way a browser does it, in a browser of its own that knows nothing of Nyxara and forgets
//! everything afterwards. When the site wants something first, such as a sign-in or a check that a person is there, its page is shown and
//! the user does it: nothing is skipped or filled in.

use crate::frame::Frame;
use anyhow::{bail, Result};
use nyxara_manager::downloads::{self, Cancelled, NeedsBrowser, MOST};
use nyxara_manager::disk;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::webview::{NewWindowResponse, PermissionResponse};
use tauri::{Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const NOTE: &str = "This site wants something from you first. Start the download here, and Nyxara does the rest.";
/// A page has so long to start the download by itself.
const PAUSE: Duration = Duration::from_millis(2500);
/// A site that never answers.
const PATIENCE: Duration = Duration::from_secs(45);

enum Said {
    /// The address led to a page, or nowhere.
    Loaded(bool),
    Offered,
    Came(u64, u64),
    Done(PathBuf),
    TooLarge,
    Stopped(i32),
    /// The user has closed the page.
    Closed,
}

/// A name for the file that Windows accepts, from what the site calls it.
fn file_name(offered: &Path) -> String {
    downloads::file_name(&disk::name(offered))
}

pub fn fetch(frame: &Frame, address: &str, folder: &Path, progress: &dyn Fn(u64, u64, f64), stopped: &dyn Fn() -> bool) -> Result<PathBuf> {
    static NUMBER: AtomicU32 = AtomicU32::new(1);
    let address: Url = address.parse()?;
    if address.scheme() != "https" {
        bail!("That address is not safe to open.");
    }
    disk::make_dir(folder)?;
    let (say, hear) = channel();
    let window = open(frame, &format!("site-{}", NUMBER.fetch_add(1, Ordering::Relaxed)), &address, folder, say)?;
    let result = follow(frame, &window, hear, progress, stopped);
    let _ = window.destroy();                            // a download that still runs ends with it
    if result.is_err() { let _ = disk::remove_tree(folder); }
    result
}

fn open(frame: &Frame, label: &str, address: &Url, folder: &Path, say: Sender<Said>) -> Result<WebviewWindow> {
    let (handle, own) = (frame.handle()?, frame.window()?);
    let store = std::env::temp_dir().join("nyxara-sites");
    let opens = handle.clone();
    let name = label.to_string();
    let title = format!("{}: {}", address.host_str().unwrap_or(""), frame.say(NOTE));
    let window = WebviewWindowBuilder::new(handle, label, WebviewUrl::External("about:blank".parse()?)).title(title).inner_size(1000.0, 720.0).visible(false).owner(&own)?.incognito(true)
        .data_directory(store).disable_drag_drop_handler().general_autofill_enabled(false).on_permission_request(|_, _| PermissionResponse::Deny)
        .on_navigation(|address| matches!(address.scheme(), "https" | "about" | "data" | "blob"))
        .on_new_window(move |address, _| {               // a link for a new window opens in this one
            if let Some(window) = opens.get_webview_window(&name).filter(|_| address.scheme() == "https") { let _ = window.navigate(address); }
            NewWindowResponse::Deny
        }).build()?;
    let closed = say.clone();
    window.on_window_event(move |event| if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) { let _ = closed.send(Said::Closed); });
    watch(&window, folder.into(), say)?;
    window.navigate(address.clone())?;
    Ok(window)
}

/// What the browser says about pages and files.
#[cfg(windows)]
fn watch(window: &WebviewWindow, folder: PathBuf, say: Sender<Said>) -> Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_4, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS};
    use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler, NavigationCompletedEventHandler, StateChangedEventHandler};
    use windows::core::{Interface, HSTRING, PWSTR};
    let failed = say.clone();
    Ok(window.with_webview(move |view| {
        let wired: windows::core::Result<()> = (|| unsafe {
            let core = view.controller().CoreWebView2()?;
            let loads = say.clone();
            core.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, about| {
                let mut good = Default::default();
                if let Some(about) = about { about.IsSuccess(&mut good)?; }
                let _ = loads.send(Said::Loaded(good.as_bool()));
                Ok(())
            })), &mut 0)?;
            core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |_, about| {
                let Some(about) = about else { return Ok(()) };
                let mut offered = PWSTR::null();
                about.ResultFilePath(&mut offered)?;
                let target = folder.join(file_name(Path::new(&take_pwstr(offered))));
                about.SetResultFilePath(&HSTRING::from(target.as_os_str()))?;
                about.SetHandled(true)?;                 // without the browser's own list of downloads
                let (file, came, ended) = (about.DownloadOperation()?, say.clone(), say.clone());
                file.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |file, _| {
                    let Some(file) = file else { return Ok(()) };
                    let (mut done, mut all) = (0, 0);
                    file.BytesReceived(&mut done)?;
                    file.TotalBytesToReceive(&mut all)?;
                    if done.max(0) as u64 > MOST {
                        let _ = came.send(Said::TooLarge);
                        return file.Cancel();
                    }
                    let _ = came.send(Said::Came(done.max(0) as u64, all.max(0) as u64));
                    Ok(())
                })), &mut 0)?;
                file.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |file, _| {
                    let Some(file) = file else { return Ok(()) };
                    let (mut state, mut why) = Default::default();
                    file.State(&mut state)?;
                    if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                        let _ = ended.send(Said::Done(target.clone()));
                    } else if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                        file.InterruptReason(&mut why)?;
                        let _ = ended.send(Said::Stopped(why.0));
                    }
                    Ok(())
                })), &mut 0)?;
                let _ = say.send(Said::Offered);
                Ok(())
            })), &mut 0)
        })();
        if wired.is_err() { let _ = failed.send(Said::Loaded(false)); }
    })?)
}

#[cfg(not(windows))]
fn watch(_window: &WebviewWindow, _folder: PathBuf, say: Sender<Said>) -> Result<()> {
    let _ = say.send(Said::Loaded(false));
    Ok(())
}

fn follow(frame: &Frame, window: &WebviewWindow, hear: std::sync::mpsc::Receiver<Said>, progress: &dyn Fn(u64, u64, f64), stopped: &dyn Fn() -> bool) -> Result<PathBuf> {
    let (start, mut begun, mut told) = (Instant::now(), None::<Instant>, Instant::now());
    let (mut page, mut shown) = (None::<(Instant, bool)>, false);
    loop {
        match hear.recv_timeout(Duration::from_millis(200)) {
            Ok(Said::Done(path)) => return Ok(path),
            Ok(Said::Offered) => {
                begun.get_or_insert_with(Instant::now);
                let _ = window.hide();
            }
            Ok(Said::Came(done, all)) if told.elapsed() > Duration::from_millis(150) => {
                told = Instant::now();
                progress(done, all, done as f64 / begun.map_or(0.2, |begun| begun.elapsed().as_secs_f64().max(0.2)));
            }
            Ok(Said::Loaded(good)) => page = Some((Instant::now(), good)),
            Ok(Said::TooLarge) => bail!("The file is too large."),
            Ok(Said::Stopped(why)) => return Err(NeedsBrowser(format!("The download stopped (reason {why}). Your own browser gets the file.")).into()),
            Ok(Said::Closed) if begun.is_none() => return Err(Cancelled.into()),
            Err(RecvTimeoutError::Disconnected) => return Err(NeedsBrowser(String::new()).into()),
            _ => {}
        }
        if stopped() || frame.is_leaving() {
            return Err(Cancelled.into());
        }
        if begun.is_some() || shown { continue; }
        match page {
            Some((since, true)) if since.elapsed() > PAUSE => {
                shown = true;
                window.show()?;
                window.set_focus()?;
            }
            Some((since, false)) if since.elapsed() > PAUSE => return Err(NeedsBrowser(String::new()).into()),
            _ if start.elapsed() > PATIENCE => return Err(NeedsBrowser(String::new()).into()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_cannot_choose_a_place() {
        assert_eq!(file_name(Path::new(r"C:\Users\one\Downloads\my mod.zip")), "my mod.zip");
        assert_eq!(file_name(Path::new("")), "mod.zip");
        let long = file_name(Path::new(&format!("{}.zip", "a".repeat(300))));
        assert!(long.ends_with(".zip") && long.len() == 120);
    }
}
