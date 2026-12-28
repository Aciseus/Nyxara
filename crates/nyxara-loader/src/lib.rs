//! Nyxara's mod loader. It lies in the mods folder of the program that runs the game, beside the folder `rpf` with the
//! changed archives. When the game opens one of its files to read it, and `rpf` has one at the same place, the game gets
//! that one. Nothing in the game's folder is ever written to.
//!
//! The program loads this library first and then the game. From then on:
//! 1. Windows tells about the game as soon as it is in memory (`loaded`).
//! 2. The game no longer turns down archives whose signature is not right (`signature`).
//! 3. When the game starts, the functions it opens files with are known, and ours take their place (`opens`).
//!
//! What happens is written down in `nyxara_mods.log`, beside the loader.
//!
//! A program that reads only a folder of its own gets the loader as a link. `nyxara_mods.txt` beside the link then says which folder
//! the changed archives and the log are in.
#![cfg(windows)]

// Every file names Nyxara's own code by the name of its crate, here too.
extern crate self as nyxara_mods;

mod archives;
mod detour;
mod image;
mod journal;
mod memory;
mod opens;
mod signature;

use nyxara_mods::image::Image;
use nyxara_mods::journal::note;
use std::ffi::{c_void, OsString};
use std::fs::File;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HMODULE, UNICODE_STRING};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW};

/// The game is far larger than any library that comes with it or with a mod.
const SMALLEST_GAME: usize = 64 << 20;

/// How the programs that run the game name their copy of it, before `-image-`.
const LAYERS: [&str; 3] = ["victory", "larp", "darner"];

/// What Windows says about a library that it has loaded.
#[repr(C)]
struct Loaded {
    flags: u32,
    path: *const UNICODE_STRING,
    name: *const UNICODE_STRING,
    base: *const c_void,
    size: u32,
}

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn LdrRegisterDllNotification(flags: u32, told: unsafe extern "system" fn(u32, *const Loaded, *mut c_void), context: *mut c_void, cookie: *mut *mut c_void) -> i32;
    fn RtlGetCurrentPeb() -> *const u8;
}

static FOUND: AtomicBool = AtomicBool::new(false);
/// Where the game lies in memory, and what it takes to open files.
static GAME: OnceLock<Game> = OnceLock::new();
/// The start of the game, as it was.
static START: AtomicUsize = AtomicUsize::new(0);

struct Game {
    base: usize,
    /// Where the game keeps the addresses of `opens::NAMES`.
    slots: [Option<u32>; 2],
}

/// # Safety
/// Only Windows calls this.
#[no_mangle]
pub unsafe extern "system" fn DllMain(own: HMODULE, reason: u32, _: *mut c_void) -> i32 {
    const LOADED: u32 = 1;
    if reason == LOADED {
        let _ = std::panic::catch_unwind(|| begin(own));
    }
    1
}

fn begin(own: HMODULE) {
    let Some(folder) = path_of(own).and_then(|path| Some(path.parent()?.to_path_buf())) else { return };
    stay(own);
    let folder = home_of(folder);
    journal::open(&folder.join("nyxara_mods.log"));
    archives::list(&folder.join("rpf"));

    // the game as a program of its own: it is in memory already, and knows its functions
    let program = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    if Image::in_memory(program).is_some_and(|image| image.is_game()) {
        note!("this program is the game itself");
        return found(program, true);
    }
    let mut cookie = std::ptr::null_mut();
    match unsafe { LdrRegisterDllNotification(0, loaded, std::ptr::null_mut(), &mut cookie) } {
        0 => note!("waiting for the game"),
        error => note!("Windows does not tell when the game is loaded (error {error:#X}): changed archives are not used"),
    }
}

/// Where the changed archives are: the folder that `nyxara_mods.txt` names, if it has any, and otherwise that of the loader.
fn home_of(beside: PathBuf) -> PathBuf {
    let named = std::fs::read_to_string(beside.join("nyxara_mods.txt")).ok();
    let named = named.map(|text| PathBuf::from(text.trim_start_matches('\u{FEFF}').trim()));
    named.filter(|folder| folder.is_absolute() && folder.join("rpf").is_dir()).unwrap_or(beside)
}

/// The game goes on using the loader, so nobody may unload it.
fn stay(own: HMODULE) {
    const PIN_BY_ADDRESS: u32 = 1 | 4;
    let mut same = std::ptr::null_mut();
    unsafe { GetModuleHandleExW(PIN_BY_ADDRESS, own as *const u16, &mut same) };
}

fn path_of(library: HMODULE) -> Option<PathBuf> {
    let mut path = vec![0; 1 << 15];
    let length = unsafe { GetModuleFileNameW(library, path.as_mut_ptr(), path.len() as u32) } as usize;
    (0 < length && length < path.len()).then(|| OsString::from_wide(&path[..length]).into())
}

unsafe extern "system" fn loaded(reason: u32, library: *const Loaded, _: *mut c_void) {
    const LOADED: u32 = 1;
    if reason != LOADED || library.is_null() || (*library).size < SMALLEST_GAME as u32 {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        let (base, name) = ((*library).base as usize, text((*library).name));
        let name = name.to_ascii_lowercase();
        let named = LAYERS.iter().any(|layer| name.strip_prefix(layer).is_some_and(|rest| rest.starts_with("-image-")));
        if named || Image::in_memory(base).is_some_and(|image| image.is_game()) {
            found(base, false);
        }
    });
}

unsafe fn text(from: *const UNICODE_STRING) -> String {
    match from.as_ref().filter(|text| !text.Buffer.is_null()) {
        Some(text) => String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer, text.Length as usize / 2)),
        None => String::new(),
    }
}

/// The game is in memory. `ready`: it knows its functions already. Otherwise it does when it starts.
fn found(base: usize, ready: bool) {
    if FOUND.swap(true, Ordering::SeqCst) {
        return;
    }
    note!("the game is at {base:#X}");
    // The copy in memory does not say where it starts and what it needs, so that nothing of it runs too early. The file does.
    let file = program_file(&command_line());
    let image = match &file {
        Some(path) => {
            let folder = path.parent().unwrap_or(Path::new(""));
            note!("its file is {}", path.display());
            archives::set_game(folder);
            File::open(path).ok().and_then(Image::in_file)
        }
        None => Image::in_memory(base),
    };
    let Some(image) = image else { return note!("that file is no program: nothing is changed, and the game reads its own archives") };
    let slots = image.imports(opens::NAMES);
    if image.start == 0 {
        return note!("where the game starts is not known: nothing is changed, and the game reads its own archives");
    }
    for (name, slot) in opens::NAMES.iter().zip(slots) {
        note!("{name}: {}", slot.map_or("the game does not use it".into(), |slot| format!("the game keeps its address at +{slot:#X}")));
    }
    signature::switch_off(base);
    if GAME.set(Game { base, slots }).is_err() {
        return;
    }
    if ready {
        return opens::replace(base, slots);
    }
    let start = detour::past_entry(base + image.start as usize);
    match detour::Detour::new(start, game_starts as *const () as usize) {
        Ok(detour) => {
            START.store(detour.original, Ordering::SeqCst);
            // the game does not run yet
            match detour::put(&[detour], false) {
                true => note!("the game's start at {start:#X} goes through the loader"),
                false => note!("Windows does not let the game's start be changed, so changed archives are not used"),
            }
        }
        Err(problem) => note!("the game's start at {start:#X} is left as it is, so changed archives are not used: {problem}"),
    }
}

/// Stands in for the start of the game. By now it knows all its functions.
unsafe extern "system" fn game_starts(a: usize, b: usize, c: usize, d: usize) -> usize {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::SeqCst) {
        let _ = std::panic::catch_unwind(|| {
            if let Some(game) = GAME.get() {
                opens::replace(game.base, game.slots);
            }
        });
    }
    let start: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(START.load(Ordering::SeqCst));
    start(a, b, c, d)
}

/// The command line of the program that runs the game, from where Windows keeps it. What the usual function answers may be
/// the command line that the program made for the game.
fn command_line() -> String {
    const PARAMETERS: usize = 0x20;
    const COMMAND_LINE: usize = 0x70;
    unsafe {
        let parameters = *(RtlGetCurrentPeb().add(PARAMETERS) as *const *const u8);
        if parameters.is_null() { String::new() } else { text(parameters.add(COMMAND_LINE) as *const UNICODE_STRING) }
    }
}

/// The first program that the command line names after the one that runs, if it is there.
fn program_file(line: &str) -> Option<PathBuf> {
    let programs = words(line).into_iter().skip(1).filter(|word| word.to_ascii_lowercase().ends_with(".exe")).map(PathBuf::from);
    let path = programs.into_iter().find(|path| path.is_file())?;
    Some(std::path::absolute(&path).unwrap_or(path))
}

/// The words of a command line. Quotes keep the spaces in a path together.
fn words(line: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => words.push(String::new()),
            _ => words.last_mut().unwrap().push(letter),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use nyxara_mods::*;

    #[test]
    fn words_of_a_command_line() {
        let line = r#""C:\Pro grams\vodka.exe" run  "C:\Games\GTA VI\game.exe" --console series-s	-- -x"#;
        assert_eq!(words(line), [r"C:\Pro grams\vodka.exe", "run", r"C:\Games\GTA VI\game.exe", "--console", "series-s", "--", "-x"]);
        assert!(words("").is_empty());
    }

    #[test]
    fn a_link_knows_where_the_changed_archives_are() {
        let folder = std::env::temp_dir().join(format!("nyxara loader home {}", std::process::id()));
        let (beside, mods) = (folder.join("launcher"), folder.join("Müll und Mods"));
        std::fs::create_dir_all(&beside).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        assert_eq!(home_of(beside.clone()), beside);
        std::fs::write(beside.join("nyxara_mods.txt"), format!("\u{FEFF}{}\r\n", mods.display())).unwrap();
        assert_eq!(home_of(beside.clone()), beside, "nothing is there yet");
        std::fs::create_dir(mods.join("rpf")).unwrap();
        assert_eq!(home_of(beside.clone()), mods);
        std::fs::write(beside.join("nyxara_mods.txt"), "mods").unwrap();
        assert_eq!(home_of(beside.clone()), beside, "only a whole path says where that is");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_game_is_the_first_program_after_the_one_that_runs() {
        let own = std::env::current_exe().unwrap();
        let line = |rest: &str| format!(r#""C:\a.exe" {rest}"#);
        assert_eq!(program_file(&line("run --execute")), None);
        assert_eq!(program_file(&line(r"run C:\nowhere\game.exe")), None);
        assert_eq!(program_file(&line(&format!(r#"C:\nowhere\game.exe "{}""#, own.display()))), Some(own.clone()));
        assert_eq!(program_file(&format!(r#""{}""#, own.display())), None, "the program that runs is not the game");
        assert!(command_line().contains(&*own.file_name().unwrap().to_string_lossy()));
    }
}
