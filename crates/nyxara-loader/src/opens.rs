//! The functions that the game opens files with, and ours in their place. The program that runs the game has its own ones,
//! which it uses for everything that the game reads, so the functions themselves are replaced and not only what the game
//! knows of them.

use nyxara_mods::archives::{self, Changed};
use nyxara_mods::detour::{self, Detour};
use nyxara_mods::journal::note;
use nyxara_mods::memory;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{PoisonError, RwLock};
use windows_sys::core::{BOOL, PCWSTR};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, GENERIC_ALL, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{SetFilePointerEx, CREATEFILE2_EXTENDED_PARAMETERS, FILE_APPEND_DATA, FILE_CURRENT, FILE_WRITE_DATA};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

/// What the game opens files with.
pub const NAMES: [&str; 2] = ["CreateFileW", "CreateFile2"];

type CreateFileW = unsafe extern "system" fn(PCWSTR, u32, u32, *const SECURITY_ATTRIBUTES, u32, u32, HANDLE) -> HANDLE;
type CreateFile2 = unsafe extern "system" fn(PCWSTR, u32, u32, u32, *const CREATEFILE2_EXTENDED_PARAMETERS) -> HANDLE;
type ReadFile = unsafe extern "system" fn(HANDLE, *mut u8, u32, *mut u32, *mut OVERLAPPED) -> BOOL;
type CloseHandle = unsafe extern "system" fn(HANDLE) -> BOOL;

static CREATE_FILE_W: Original<CreateFileW> = Original::new();
static CREATE_FILE_2: Original<CreateFile2> = Original::new();
static READ_FILE: Original<ReadFile> = Original::new();
static CLOSE_HANDLE: Original<CloseHandle> = Original::new();

/// A function as it was before ours took its place.
struct Original<F>(AtomicUsize, PhantomData<F>);

impl<F: Copy> Original<F> {
    const fn new() -> Self {
        Self(AtomicUsize::new(0), PhantomData)
    }

    fn get(&self) -> F {
        // set before ours can be called
        unsafe { std::mem::transmute_copy(&self.0.load(Ordering::Acquire)) }
    }
}

/// Puts ours in place. `slots`: where the game keeps the addresses of its `NAMES`.
pub fn replace(base: usize, slots: [Option<u32>; 2]) {
    let known = slots.map(|slot| memory::pointer(base + slot? as usize));
    // the names of these four, where they are, ours, and where to keep the old one
    let mut wanted = vec![
        ("CreateFileW", known[0], create_file_w as *const () as usize, &CREATE_FILE_W.0),
        ("CreateFile2", known[1], create_file_2 as *const () as usize, &CREATE_FILE_2.0),
    ];
    if archives::any() {
        // only to write down what the game reads
        let library = unsafe { GetModuleHandleA(c"kernelbase.dll".as_ptr().cast()) };
        let of_windows = |name: &std::ffi::CStr| unsafe { GetProcAddress(library, name.as_ptr().cast()) }.map(|function| function as usize);
        wanted.push(("ReadFile", of_windows(c"ReadFile"), read_file as *const () as usize, &READ_FILE.0));
        wanted.push(("CloseHandle", of_windows(c"CloseHandle"), close_handle as *const () as usize, &CLOSE_HANDLE.0));
    }
    let mut detours = Vec::new();
    for (name, place, ours, original) in wanted {
        let Some(place) = place else { continue };
        match Detour::new(place, ours) {
            Ok(detour) => {
                original.store(detour.original, Ordering::Release);
                detours.push(detour);
                note!("{name} at {place:#X} is about to go through the loader");
            }
            Err(problem) => note!("{name} at {place:#X} is left as it is: {problem}"),
        }
    }
    match detour::put(&detours, true) {
        true => note!("done: the game gets the changed archives"),
        false => note!("Windows does not let these functions be changed, so changed archives are not used"),
    }
}

/// Our own part of a call. Whatever goes wrong in it, the game gets its answer, and the last error stays what it was.
fn quietly<T>(work: impl FnOnce() -> T) -> Option<T> {
    unsafe {
        let error = GetLastError();
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok();
        SetLastError(error);
        answer
    }
}

unsafe extern "system" fn create_file_w(path: PCWSTR, access: u32, share: u32, security: *const SECURITY_ATTRIBUTES, how: u32, flags: u32, template: HANDLE) -> HANDLE {
    open(path, access, |path| CREATE_FILE_W.get()(path, access, share, security, how, flags, template))
}

unsafe extern "system" fn create_file_2(path: PCWSTR, access: u32, share: u32, how: u32, more: *const CREATEFILE2_EXTENDED_PARAMETERS) -> HANDLE {
    open(path, access, |path| CREATE_FILE_2.get()(path, access, share, how, more))
}

/// Opens the changed file for this path. If there is none, or if it is gone or locked by now, opens what was asked for.
unsafe fn open(path: PCWSTR, access: u32, open: impl Fn(PCWSTR) -> HANDLE) -> HANDLE {
    let Some(changed) = quietly(|| changed_for(&text(path)?, access)).flatten() else { return open(path) };
    let file = open(changed.wide.as_ptr());
    if file == INVALID_HANDLE_VALUE {
        let error = GetLastError();
        quietly(|| note!("  it does not open (error {error}), so the game gets its own"));
        return open(path);
    }
    quietly(|| watch(file, changed));
    file
}

unsafe fn text(path: PCWSTR) -> Option<String> {
    const LONGEST: usize = 1 << 15;
    let length = (0..LONGEST).find(|&index| path.is_null() || *path.add(index) == 0)?;
    (!path.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(path, length)))
}

fn changed_for(path: &str, access: u32) -> Option<&'static Changed> {
    const WRITING: u32 = GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA | FILE_APPEND_DATA;
    // the first ones show whether the game asks for its archives at all
    const NOTED: u32 = 400;
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let name = path.to_ascii_lowercase();
    if (name.ends_with(".rpf") || name.ends_with(".ttpf")) && OPENED.load(Ordering::Relaxed) < NOTED {
        OPENED.fetch_add(1, Ordering::Relaxed);
        note!("open {path}");
    }
    let changed = archives::instead_of(path).filter(|_| access & WRITING == 0)?;
    note!("  -> {}", changed.path.display());
    Some(changed)
}

/// The changed files that are open.
static OPEN: RwLock<BTreeMap<usize, &'static Changed>> = RwLock::new(BTreeMap::new());

fn watch(file: HANDLE, changed: &'static Changed) {
    if READ_FILE.0.load(Ordering::Acquire) != 0 && CLOSE_HANDLE.0.load(Ordering::Acquire) != 0 {
        OPEN.write().unwrap_or_else(PoisonError::into_inner).insert(file as usize, changed);
    }
}

fn watched(file: HANDLE) -> Option<&'static Changed> {
    OPEN.read().unwrap_or_else(PoisonError::into_inner).get(&(file as usize)).copied()
}

unsafe extern "system" fn read_file(file: HANDLE, into: *mut u8, length: u32, done: *mut u32, at: *mut OVERLAPPED) -> BOOL {
    quietly(|| {
        if let Some(changed) = watched(file) {
            note_read(file, changed, length, at);
        }
    });
    READ_FILE.get()(file, into, length, done, at)
}

unsafe fn note_read(file: HANDLE, changed: &Changed, length: u32, at: *const OVERLAPPED) {
    const NOTED: u32 = 200_000;
    static READS: AtomicU32 = AtomicU32::new(0);
    if READS.load(Ordering::Relaxed) >= NOTED {
        return;
    }
    READS.fetch_add(1, Ordering::Relaxed);
    let from = match at.as_ref() {
        Some(at) => u64::from(at.Anonymous.Anonymous.OffsetHigh) << 32 | u64::from(at.Anonymous.Anonymous.Offset),
        None => {
            let mut now = 0;
            SetFilePointerEx(file, 0, &mut now, FILE_CURRENT);
            now as u64
        }
    };
    // `mod reads` in nyxara-engine/src/mods.rs reads these lines
    note!("read {} {from:#X} +{length:#X}", changed.path.display());
}

unsafe extern "system" fn close_handle(file: HANDLE) -> BOOL {
    quietly(|| {
        // Windows gives the same number to the next file. Most of what is closed is not ours, and looking is cheaper.
        if watched(file).is_some() {
            OPEN.write().unwrap_or_else(PoisonError::into_inner).remove(&(file as usize));
        }
    });
    CLOSE_HANDLE.get()(file)
}
