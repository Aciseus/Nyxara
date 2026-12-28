//! Runs the finished loader without the game. A test writes a small program that has what the loader looks for in the
//! game. Then it starts itself again as the program that runs the game (`launcher`): it loads the loader and a copy of
//! that small one, gives it its functions, starts it and opens files. What it finds is what the test looks at.
//!
//! `NYXARA_LOADER=<file>` tries another loader. `NYXARA_GAME_DIR=<game folder>` and `--ignored real_game` looks for the
//! same things in the real game, of which nothing is run.
#![cfg(windows)]

use std::ffi::c_void;
use std::fmt::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use windows_sys::core::{BOOL, PCWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFile2, CreateFileW, ReadFile, SetFilePointerEx, CREATEFILE2_EXTENDED_PARAMETERS, FILE_BEGIN, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
use windows_sys::Win32::System::IO::OVERLAPPED;

const FOLDER: &str = "NYXARA_TEST_FOLDER";
const IMAGE: &str = "NYXARA_TEST_IMAGE";

// ---------------------------------------------------------------- the small program

const CODE: u32 = 0x1000;
const START: usize = 0x40;
const CHECK: usize = 0x80;
const DATA: u32 = 0x2000;
const NAMES: u32 = DATA + 0x100;
const SLOTS: u32 = DATA + 0x200;
const LIBRARY: u32 = DATA + 0x300;
const DEBUG: u32 = DATA + 0x400;
/// Where the program notes that it has started, in the large empty part that makes it as big as the game.
const EMPTY: u32 = 0x3000;
const SIZE: u32 = EMPTY + (65 << 20);

/// `copy`: without where it starts and what it needs, as it lies in memory. `named`: with the name of the game's file.
fn program(copy: bool, named: bool) -> Vec<u8> {
    let mut file = vec![0; 0x1800];
    let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"MZ");
    put(0x3C, &0x80_u32.to_le_bytes());
    put(0x80, b"PE\0\0");
    let half = |numbers: &[u16]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    let words = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    put(0x84, &half(&[0x8664, 3]));
    put(0x94, &half(&[240, 0x2022]));
    let header = 0x98;
    put(header, &half(&[0x20B]));
    put(header + 16, &words(&[if copy { 0 } else { CODE }, CODE]));
    put(header + 24, &0x1_8000_0000_u64.to_le_bytes());
    put(header + 32, &words(&[0x1000, 0x200]));
    put(header + 40, &half(&[6, 0, 0, 0, 6, 0]));
    put(header + 56, &words(&[SIZE, 0x400]));
    put(header + 68, &half(&[3, 0x160]));
    put(header + 72, &words(&[0x10_0000, 0, 0x1000, 0, 0x10_0000, 0, 0x1000, 0, 0, 16]));
    if !copy {
        put(header + 120, &words(&[DATA, 60]));
    }
    if named {
        put(header + 160, &words(&[DEBUG, 28]));
    }
    // name, size, place, size in the file, place in the file, what it is
    let sections: [(&[u8], [u32; 4], u32); 3] =
        [(b".text", [0x1000, CODE, 0x200, 0x400], 0x6000_0020), (b".data", [0x1000, DATA, 0x1000, 0x800], 0xC000_0040), (b".bss", [SIZE - EMPTY, EMPTY, 0, 0], 0xC000_0080)];
    for (index, (name, numbers, flags)) in sections.into_iter().enumerate() {
        let at = header + 240 + 40 * index;
        put(at, name);
        put(at + 8, &words(&numbers));
        put(at + 36, &words(&[flags]));
    }

    let code = |offset: usize| 0x400 + offset;
    let near = |from: usize, to: usize| (to as i32 - from as i32 - 4).to_le_bytes();
    // sub rsp,28h; call an empty function; add rsp,28h; jmp START
    put(code(0), &[0x48, 0x83, 0xEC, 0x28, 0xE8]);
    put(code(5), &near(5, 0x20));
    put(code(9), &[0x48, 0x83, 0xC4, 0x28, 0xE9]);
    put(code(14), &near(14, START));
    put(code(0x20), &[0xC3]);
    // mov dword [EMPTY],1; mov eax,42; ret
    put(code(START), &[0xC7, 0x05]);
    put(code(START + 2), &((EMPTY - CODE) as i32 - START as i32 - 10).to_le_bytes());
    put(code(START + 6), &[1, 0, 0, 0, 0xB8, 42, 0, 0, 0, 0xC3]);
    // whether to check a signature: mov al,[rdx+8]; test al,1; sete dl; jmp to: movzx eax,dl; ret
    put(code(CHECK), &[0x8A, 0x42, 0x08, 0xA8, 0x01, 0x0F, 0x94, 0xC2, 0xE9]);
    put(code(CHECK + 9), &near(CHECK + 9, 0xA0));
    put(code(0xA0), &[0x0F, 0xB6, 0xC2, 0xC3]);

    let data = |place: u32| (0x800 + place - DATA) as usize;
    // a library that is not of interest first, then the one with the functions
    put(data(DATA), &words(&[NAMES, 0, 0, LIBRARY + 0x80, SLOTS, NAMES + 0x20, 0, 0, LIBRARY, SLOTS + 0x20]));
    let functions = [(0_u64, "CreateFileA"), (0x20, "CreateFileW"), (0x28, "GetLastError"), (0x30, "CreateFile2")];
    for (index, (offset, name)) in functions.into_iter().enumerate() {
        let place = LIBRARY + 0x10 + 0x18 * index as u32;
        put(data(NAMES) + offset as usize, &u64::from(place).to_le_bytes());
        put(data(place) + 2, name.as_bytes());
    }
    // one by its number
    put(data(NAMES) + 0x38, &(1_u64 << 63 | 7).to_le_bytes());
    put(data(LIBRARY), b"KERNEL32.dll");
    put(data(LIBRARY + 0x80), b"OTHER.dll");
    put(data(DEBUG), &words(&[0, 0, 0, 2, 0x60, DEBUG + 0x20, 0]));
    put(data(DEBUG + 0x20), b"RSDS");
    put(data(DEBUG + 0x38), b"D:\\build\\game_scarlett_master.pdb");
    file
}

// ---------------------------------------------------------------- the program that runs the game

static GAME: OnceLock<PathBuf> = OnceLock::new();

/// The launcher gives the game its folder as drive G:.
unsafe fn real(path: PCWSTR) -> Vec<u16> {
    let length = (0..).find(|&index| *path.add(index) == 0).unwrap();
    let path = String::from_utf16_lossy(std::slice::from_raw_parts(path, length));
    match path.strip_prefix(r"G:\") {
        Some(rest) => wide(&GAME.get().unwrap().join(rest)),
        None => wide(Path::new(&path)),
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

unsafe extern "system" fn launcher_opens(path: PCWSTR, access: u32, share: u32, security: *const SECURITY_ATTRIBUTES, how: u32, flags: u32, template: HANDLE) -> HANDLE {
    CreateFileW(real(path).as_ptr(), access, share, security, how, flags, template)
}

unsafe extern "system" fn launcher_opens_2(path: PCWSTR, access: u32, share: u32, how: u32, more: *const CREATEFILE2_EXTENDED_PARAMETERS) -> HANDLE {
    CreateFile2(real(path).as_ptr(), access, share, how, more)
}

type OpensW = unsafe extern "system" fn(PCWSTR, u32, u32, *const SECURITY_ATTRIBUTES, u32, u32, HANDLE) -> HANDLE;
type Opens2 = unsafe extern "system" fn(PCWSTR, u32, u32, u32, *const CREATEFILE2_EXTENDED_PARAMETERS) -> HANDLE;

/// The first letters of a file that was opened, or the error.
unsafe fn first(file: HANDLE) -> String {
    if file == INVALID_HANDLE_VALUE {
        return format!("error {}", GetLastError());
    }
    let (mut letters, mut length) = ([0; 16], 0);
    let done: BOOL = ReadFile(file, letters.as_mut_ptr(), 16, &mut length, std::ptr::null_mut());
    CloseHandle(file);
    if done == 0 { "cannot be read".into() } else { String::from_utf8_lossy(&letters[..length as usize]).into_owned() }
}

/// Not a test of its own: the others start it.
#[test]
#[ignore = "the other tests start this"]
fn launcher() {
    let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else { return };
    GAME.set(folder.join("game")).unwrap();
    let image = std::env::var(IMAGE).unwrap();
    let mut said = String::new();
    unsafe {
        let link = folder.join("beside/nyxara_mods.dll");
        let loader = if link.is_file() { link } else { folder.join("mods/nyxara_mods.dll") };
        assert!(!LoadLibraryW(wide(&loader).as_ptr()).is_null(), "the loader cannot be loaded");
        let base = LoadLibraryW(wide(&folder.join(&image)).as_ptr()) as *mut u8;
        assert!(!base.is_null(), "{image} cannot be loaded: {}", GetLastError());
        let entry = base.add(CODE as usize);

        let slot = |offset: u32| base.add((SLOTS + 0x20 + offset) as usize) as *mut usize;
        slot(0).write(launcher_opens as OpensW as usize);
        slot(0x10).write(launcher_opens_2 as Opens2 as usize);
        let start: extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(entry);
        writeln!(said, "start: {} {}", start(1, 2, 3, 4), *(base.add(EMPTY as usize) as *const u32)).unwrap();
        writeln!(said, "entry kept: {}", std::slice::from_raw_parts(entry, 18) == &program(true, false)[0x400..0x400 + 18]).unwrap();
        // a device that is not trusted
        let check: extern "system" fn(usize, *const u8) -> usize = std::mem::transmute(base.add(CODE as usize + CHECK));
        writeln!(said, "checks signatures: {}", check(0, [0; 16].as_ptr())).unwrap();

        let opens: OpensW = std::mem::transmute(slot(0).read());
        let opens_2: Opens2 = std::mem::transmute(slot(0x10).read());
        std::fs::remove_file(folder.join("mods/rpf/gone.rpf")).unwrap();
        let game = GAME.get().unwrap().display().to_string();
        let paths = [
            r"G:\common.rpf".to_string(), r"G:\.\COMMON.rpf".into(), "G:\\data/ttdb\\x.ttpf".into(), r"G:\pack\data\ttdb\x.ttpf".into(), r"G:\other.rpf".into(), r"G:\gone.rpf".into(),
            r"G:\nowhere.rpf".into(), r"G:\new\only.rpf".into(), format!(r"{game}\common.rpf"), format!(r"\\?\{game}\data\ttdb\x.ttpf"),
        ];
        for path in &paths {
            let name = path.replace(&game, "<game>");
            let path = wide(Path::new(path));
            SetLastError(0);
            let file = opens(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            let error = GetLastError();
            writeln!(said, "{name}: {}, then error {error}", first(file)).unwrap();
            let file = opens_2(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING, std::ptr::null());
            writeln!(said, "{name} (2): {}", first(file)).unwrap();
        }
        // to write to it: never the changed one
        let path = wide(Path::new(r"G:\common.rpf"));
        let open = |access| opens(path.as_ptr(), access, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        writeln!(said, "to write: {}", first(open(GENERIC_READ | GENERIC_WRITE))).unwrap();

        // reads that go into the log: one after another, from a place, and none after it is closed
        let file = open(GENERIC_READ);
        let (mut letters, mut length) = ([0; 8], 0);
        ReadFile(file, letters.as_mut_ptr(), 3, &mut length, std::ptr::null_mut());
        ReadFile(file, letters.as_mut_ptr(), 2, &mut length, std::ptr::null_mut());
        let mut at: OVERLAPPED = std::mem::zeroed();
        at.Anonymous.Anonymous.Offset = 6;
        ReadFile(file, letters.as_mut_ptr(), 4, &mut length, &mut at);
        writeln!(said, "from 6: {}", String::from_utf8_lossy(&letters[..length as usize])).unwrap();
        SetFilePointerEx(file, 0, std::ptr::null_mut(), FILE_BEGIN);
        CloseHandle(file);
        let other = wide(&folder.join("game/other.rpf"));
        first(CreateFileW(other.as_ptr(), GENERIC_READ, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()));
        SetLastError(77);
        CloseHandle(std::ptr::null_mut::<c_void>());
        writeln!(said, "closing nothing: error {}", GetLastError()).unwrap();
    }
    std::fs::write(folder.join("said.txt"), said).unwrap();
}

// ---------------------------------------------------------------- the tests

/// The loader as `cargo build` makes it.
fn loader() -> PathBuf {
    static LOADER: OnceLock<PathBuf> = OnceLock::new();
    let build = || {
        let mut command = Command::new(std::env::var_os("CARGO").expect("run this with cargo"));
        command.args(["build", "--package", "nyxara-loader", "--message-format", "json", "--manifest-path", concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")]);
        if !cfg!(debug_assertions) {
            command.arg("--release");
        }
        let said = String::from_utf8(command.output().unwrap().stdout).unwrap();
        let file = said.split('"').find(|part| part.ends_with(r"\\nyxara_mods.dll")).unwrap_or_else(|| panic!("the loader was not built: {said}"));
        PathBuf::from(file.replace(r"\\", r"\"))
    };
    std::env::var_os("NYXARA_LOADER").map(PathBuf::from).unwrap_or_else(|| LOADER.get_or_init(build).clone())
}

struct Try {
    folder: PathBuf,
    image: &'static str,
    /// The program's file, and what is on the command line for it.
    file: Vec<u8>,
    given: bool,
    changed: bool,
    named: bool,
    /// The loader is a link in another folder than the changed archives.
    linked: bool,
}

struct Said {
    said: Vec<String>,
    log: String,
}

impl Said {
    fn of(&self, what: &str) -> &str {
        let line = self.said.iter().find_map(|line| line.strip_prefix(what)?.strip_prefix(": "));
        line.unwrap_or_else(|| panic!("nothing about {what} in {:#?}", self.said))
    }
}

impl Try {
    fn new(name: &str, image: &'static str) -> Self {
        let folder = std::env::temp_dir().join(format!("nyxara loader {name} {}", std::process::id()));
        Self { folder, image, file: program(false, false), given: true, changed: true, named: false, linked: false }
    }

    fn run(self) -> Said {
        let own = [("common.rpf", "OWN COMMON"), ("data/ttdb/x.ttpf", "OWN STORE"), ("pack/data/ttdb/x.ttpf", "OWN PACK"), ("other.rpf", "OWN OTHER"), ("gone.rpf", "OWN GONE")];
        let changed = [("common.rpf", "NEW COMMON"), ("data/ttdb/x.ttpf", "NEW STORE"), ("new/only.rpf", "NEW ONLY")];
        let mut files: Vec<_> = own.map(|(name, text)| (format!("game/{name}"), text)).into();
        files.extend(changed.iter().filter(|_| self.changed).map(|(name, text)| (format!("mods/rpf/{name}"), *text)));
        files.push(("mods/rpf/gone.rpf".into(), "NEW GONE"));
        for (name, text) in files {
            let path = self.folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::copy(loader(), self.folder.join("mods/nyxara_mods.dll")).unwrap();
        if self.linked {
            let beside = self.folder.join("beside");
            std::fs::create_dir(&beside).unwrap();
            std::fs::hard_link(self.folder.join("mods/nyxara_mods.dll"), beside.join("nyxara_mods.dll")).unwrap();
            std::fs::write(beside.join("nyxara_mods.txt"), self.folder.join("mods").display().to_string()).unwrap();
        }
        std::fs::write(self.folder.join(self.image), program(true, self.named)).unwrap();
        let title = self.folder.join("game/title.exe");
        std::fs::write(&title, &self.file).unwrap();

        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "launcher", "--ignored"]).env(FOLDER, &self.folder).env(IMAGE, self.image);
        if self.given {
            command.arg(&title);
        }
        let output = command.output().unwrap();
        let log = std::fs::read_to_string(self.folder.join("mods/nyxara_mods.log")).unwrap_or_default();
        assert!(output.status.success(), "{}{}\n{log}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        let said = std::fs::read_to_string(self.folder.join("said.txt")).unwrap();
        std::fs::remove_dir_all(&self.folder).unwrap();
        if std::env::var_os("NYXARA_LOADER").is_some() {
            println!("{said}\n{log}");
        }
        Said { said: said.lines().map(str::to_string).collect(), log }
    }
}

/// The game reads its own archives, and nothing about it is changed.
fn is_left_alone(said: &Said) {
    assert_eq!(said.of("start"), "42 1");
    assert_eq!(said.of("checks signatures"), "1");
    assert!(said.of(r"G:\common.rpf").starts_with("OWN COMMON"));
}

fn gets_the_changed_files(name: &str, image: &'static str) {
    got_the_changed_files(Try::new(name, image).run());
}

fn got_the_changed_files(said: Said) {
    assert_eq!(said.of("start"), "42 1", "the game starts with all its instructions");
    assert_eq!(said.of("entry kept"), "true", "other mods know the game by them");
    assert_eq!(said.of("checks signatures"), "0");
    for (path, text) in [
        (r"G:\common.rpf", "NEW COMMON"), (r"G:\.\COMMON.rpf", "NEW COMMON"), ("G:\\data/ttdb\\x.ttpf", "NEW STORE"), (r"G:\pack\data\ttdb\x.ttpf", "OWN PACK"), (r"G:\other.rpf", "OWN OTHER"),
        (r"G:\gone.rpf", "OWN GONE"), (r"G:\new\only.rpf", "NEW ONLY"), (r"<game>\common.rpf", "NEW COMMON"), (r"\\?\<game>\data\ttdb\x.ttpf", "NEW STORE"),
    ] {
        assert_eq!(said.of(path), format!("{text}, then error 0"));
        assert_eq!(said.of(&format!("{path} (2)")), text);
    }
    assert_eq!(said.of(r"G:\nowhere.rpf"), "error 2, then error 2");
    assert_eq!(said.of("to write"), "OWN COMMON");
    assert_eq!(said.of("from 6"), "MMON");
    assert_eq!(said.of("closing nothing"), "error 6");

    let lines: Vec<&str> = said.log.lines().collect();
    assert!(lines.contains(&r"open G:\common.rpf") && lines.contains(&r"open G:\nowhere.rpf"));
    let reads: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("read ")?.split_once(r"\rpf\")).map(|(_, rest)| rest).collect();
    assert_eq!(reads[reads.len() - 3..], ["common.rpf 0x0 +0x3", "common.rpf 0x3 +0x2", "common.rpf 0x6 +0x4"]);
    assert!(!reads.iter().any(|read| read.starts_with("other") || read.starts_with("gone")), "{reads:#?}");
}

#[test]
fn a_link_in_the_folder_of_the_launcher() {
    got_the_changed_files(Try { linked: true, ..Try::new("linked", "victory-image-test.dll") }.run());
}

#[test]
fn victory() {
    gets_the_changed_files("victory", "victory-image-test.dll");
}

#[test]
fn larp() {
    gets_the_changed_files("larp", "larp-image-test.dll");
}

#[test]
fn darner() {
    gets_the_changed_files("darner", "Darner-Image-test.dll");
}

/// Any other program that runs the game: its copy carries the name of the game's file.
#[test]
fn another_launcher() {
    let said = Try { named: true, ..Try::new("another", "copy.dll") }.run();
    assert!(said.of(r"G:\common.rpf").starts_with("NEW COMMON"));
}

#[test]
fn a_large_library_is_not_the_game() {
    is_left_alone(&Try::new("large", "copy.dll").run());
}

#[test]
fn without_changed_files() {
    let said = Try { changed: false, ..Try::new("without", "larp-image-test.dll") }.run();
    assert!(said.of(r"G:\common.rpf").starts_with("OWN COMMON"));
    assert_eq!(said.of("checks signatures"), "0", "a mod may have put its archive into the game's folder");
}

#[test]
fn a_damaged_file_of_the_game() {
    let whole = program(false, false);
    for (index, length) in [0, 0x50, 0x120].into_iter().enumerate() {
        let said = Try { file: whole[..length].to_vec(), ..Try::new(&format!("damaged {index}"), "larp-image-test.dll") }.run();
        is_left_alone(&said);
    }
}

#[test]
fn no_file_of_the_game() {
    is_left_alone(&Try { given: false, ..Try::new("no file", "larp-image-test.dll") }.run());
}

/// It has to run on computers without Microsoft's C++ runtime.
#[test]
fn needs_only_windows() {
    let text = String::from_utf8_lossy(&std::fs::read(loader()).unwrap()).to_ascii_lowercase();
    for library in ["vcruntime140", "msvcp140", "api-ms-win-crt", "ucrtbase"] {
        assert!(!text.contains(&format!("{library}.dll")) && !text.contains(&format!("{library}-")), "it needs {library}");
    }
}

/// Everything that the loader looks for is in the real game. A copy of it is loaded like a program that runs the game does
/// it, but nothing in it is run.
#[test]
#[ignore = "needs the game: NYXARA_GAME_DIR"]
fn real_game() {
    let game = PathBuf::from(std::env::var_os("NYXARA_GAME_DIR").expect("NYXARA_GAME_DIR")).join("game_scarlett_master.exe");
    let folder = std::env::temp_dir().join(format!("nyxara loader real {}", std::process::id()));
    let mut test = Try::new("real", "larp-image-real.dll");
    test.folder = folder.clone();
    std::fs::create_dir_all(folder.join("mods/rpf")).unwrap();
    std::fs::write(folder.join("mods/rpf/common.rpf"), "NEW").unwrap();
    let mut copy = std::fs::read(&game).unwrap();
    let header = u32::from_le_bytes(copy[0x3C..0x40].try_into().unwrap()) as usize;
    let start = u32::from_le_bytes(copy[header + 40..header + 44].try_into().unwrap());
    copy[header + 22..header + 24].copy_from_slice(&0x2022_u16.to_le_bytes());
    copy[header + 40..header + 44].fill(0);
    // what it needs, thread data, and what it needs later: their places in the list of tables
    for table in [1, 9, 13] {
        copy[header + 24 + 112 + 8 * table..][..8].fill(0);
    }
    std::fs::write(folder.join(test.image), copy).unwrap();
    std::fs::copy(loader(), folder.join("mods/nyxara_mods.dll")).unwrap();
    let output = Command::new(std::env::current_exe().unwrap()).args(["--exact", "only_load", "--ignored"]).arg(&game).env(FOLDER, &folder).env(IMAGE, test.image).output().unwrap();
    let log = std::fs::read_to_string(folder.join("mods/nyxara_mods.log")).unwrap();
    let code = std::fs::read_to_string(folder.join("said.txt")).unwrap_or_default();
    std::fs::remove_dir_all(&folder).unwrap();
    println!("{log}{code}");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(log.contains("the game takes archives with any signature"));
    assert!(log.contains("goes through the loader") && log.contains("CreateFileW: the game keeps its address at"));
    assert!(code.contains(&format!("start {start:#X} kept")), "{code}");
}

#[test]
#[ignore = "another test starts this"]
fn only_load() {
    let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else { return };
    let game = std::env::args().next_back().unwrap();
    unsafe {
        assert!(!LoadLibraryW(wide(&folder.join("mods/nyxara_mods.dll")).as_ptr()).is_null());
        let begin = std::time::Instant::now();
        let base = LoadLibraryW(wide(&folder.join(std::env::var(IMAGE).unwrap())).as_ptr()) as *const u8;
        let time = begin.elapsed().as_millis();
        assert!(!base.is_null(), "the copy cannot be loaded: {}", GetLastError());
        let file = std::fs::read(game).unwrap();
        let header = u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()) as usize;
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        let start = number(header + 40);
        // the part of the file with the code
        let sections = header + 24 + usize::from(u16::from_le_bytes(file[header + 20..header + 22].try_into().unwrap()));
        let section = (0..).map(|index| sections + 40 * index).find(|&at| (number(at + 12)..number(at + 12) + number(at + 8)).contains(&start)).unwrap();
        let from = (start - number(section + 12) + number(section + 20)) as usize;
        let kept = std::slice::from_raw_parts(base.add(start as usize), 18) == &file[from..from + 18];
        // every place in the code that is different now
        let length = number(section + 8).min(number(section + 16)) as usize;
        let now = std::slice::from_raw_parts(base.add(number(section + 12) as usize), length);
        let was = &file[number(section + 20) as usize..][..length];
        let changed: Vec<_> = (0..length).filter(|&at| now[at] != was[at]).map(|at| format!("{:#X}", at as u32 + number(section + 12))).collect();
        std::fs::write(folder.join("said.txt"), format!("in {time} ms\nstart {start:#X} {}\nchanged: {}\n", if kept { "kept" } else { "changed" }, changed.join(" "))).unwrap();
    }
}
