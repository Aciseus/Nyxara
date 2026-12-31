//! What only Windows can tell or do. Elsewhere the answers are empty.

use nyxara_core::error::Result;
use nyxara_manager::util::{check_command, env_path};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Starts a program without a black window that flashes up.
pub fn quietly(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

#[cfg(windows)]
pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn is_admin() -> bool {
    #[cfg(windows)]
    return unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 };
    #[cfg(not(windows))]
    false
}

/// Start this program again, with the rights of an administrator. Windows asks the user first.
pub fn relaunch_elevated() -> Result<()> {
    #[cfg(windows)]
    {
        let program = std::env::current_exe()?;
        let arguments: Vec<String> = std::env::args().skip(1).filter(|one| one != "--elevate").collect();
        check_command(&program, arguments.iter().map(String::as_str))?;
        let line: Vec<String> = arguments.iter().map(|one| if one.contains([' ', '"']) { format!("\"{}\"", one.replace('"', "\\\"")) } else { one.clone() }).collect();
        unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), wide("runas").as_ptr(), wide(&program).as_ptr(), wide(line.join(" ")).as_ptr(), std::ptr::null(), 1);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    nyxara_core::error::bail!("Elevation is only supported on Windows.")
}

/// Hold `path` for as long as the answer lives. Nothing while another copy of Nyxara holds it. The system itself lets go of the file
/// when a program ends, however it ends, so a crash leaves nothing behind.
pub fn only_one(path: &Path, wait: Duration) -> Result<Option<File>> {
    let (file, end) = (File::options().read(true).append(true).create(true).open(path)?, Instant::now() + wait);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(_) if Instant::now() >= end => return Ok(None),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// A bell that a second start of Nyxara rings, so that the window that is open already comes up.
pub struct Bell(isize);

impl Bell {
    pub fn new(name: &str) -> Self {
        #[cfg(windows)]
        return Self(unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, wide(name).as_ptr()) } as isize);
        #[cfg(not(windows))]
        { let _ = name; Self(0) }
    }

    /// Waits until it rings. False when it never can.
    pub fn wait(&self) -> bool {
        #[cfg(windows)]
        return self.0 != 0 && unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.0 as _, u32::MAX) == 0 };
        #[cfg(not(windows))]
        false
    }

    /// Rings the bell of this name. False when nobody has one.
    pub fn ring(name: &str) -> bool {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
            let bell = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if bell.is_null() { return false; }
            windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
            let rung = SetEvent(bell) != 0;
            CloseHandle(bell);
            rung
        }
        #[cfg(not(windows))]
        { let _ = name; false }
    }
}

/// Opens a folder, a file or an address in the program that Windows uses for it.
pub fn open(target: &str) -> Result<()> {
    #[cfg(windows)]
    {
        let done = unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
        if done as isize <= 32 { nyxara_core::error::bail!("Windows could not open {target}."); }
        Ok(())
    }
    #[cfg(not(windows))]
    nyxara_core::error::bail!("{target} can only be opened on Windows.")
}

/// A program with a window has no console of its own: what it prints goes to the one it was started from.
pub fn attach_console() {
    #[cfg(windows)]
    unsafe { windows_sys::Win32::System::Console::AttachConsole(u32::MAX) };
}

/// A note of Windows beside the icon `number` that belongs to `window`.
pub fn balloon(window: isize, number: u32, title: &str, text: &str) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_INFO, NIIF_INFO, NIM_MODIFY, NOTIFYICONDATAW};
        let mut note: NOTIFYICONDATAW = std::mem::zeroed();
        (note.cbSize, note.hWnd, note.uID, note.uFlags, note.dwInfoFlags) = (std::mem::size_of::<NOTIFYICONDATAW>() as u32, window as _, number, NIF_INFO, NIIF_INFO);
        for (place, letter) in note.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()) { *place = letter; }
        for (place, letter) in note.szInfo.iter_mut().take(255).zip(text.encode_utf16()) { *place = letter; }
        Shell_NotifyIconW(NIM_MODIFY, &note);
    }
    #[cfg(not(windows))]
    let _ = (window, number, title, text);
}

/// {process id: name} of the programs with these file names.
pub fn running(names: &[&str]) -> BTreeMap<u32, String> {
    #[cfg(test)]
    if true {
        return nyxara_manager::tests::running(names);
    }
    #[allow(unused_mut)]
    let mut found = BTreeMap::new();
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let end = entry.szExeFile.iter().position(|&letter| letter == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if names.iter().any(|one| one.eq_ignore_ascii_case(&name)) {
                found.insert(entry.th32ProcessID, name);
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    #[cfg(not(windows))]
    let _ = names;
    found
}

/// The file of a running program. Nothing for one that has ended or that this user may not look at.
pub fn program_of(id: u32) -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        let program = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if program.is_null() {
            return None;
        }
        let (mut path, mut length) = (vec![0u16; 1 << 15], 1 << 15);
        let known = QueryFullProcessImageNameW(program, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(program);
        (known != 0).then(|| String::from_utf16_lossy(&path[..length as usize]).into())
    }
    #[cfg(not(windows))]
    std::fs::read_link(format!("/proc/{id}/exe")).ok()
}

pub fn system_dir() -> PathBuf {
    env_path("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()).join("System32")
}

/// Close programs and whatever they started, when they no longer answer.
pub fn end_programs(ids: impl IntoIterator<Item = u32>) {
    for id in ids {
        let _ = quietly(Command::new(system_dir().join("taskkill.exe")).args(["/PID", &id.to_string(), "/T", "/F"])).output();
    }
}

/// Memory of the largest graphics card in bytes, 0 when Windows does not say.
pub fn video_memory() -> u64 {
    #[cfg(windows)]
    {
        let cards = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let machine = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
        (0..16).filter_map(|number| machine.open_subkey(format!(r"{cards}\{number:04}")).ok()?.get_raw_value("HardwareInformation.qwMemorySize").ok())
            .map(|value| value.bytes.iter().take(8).rev().fold(0, |sum, &byte| sum << 8 | byte as u64)).max().unwrap_or(0)
    }
    #[cfg(not(windows))]
    0
}

/// Bytes that are free where this folder is.
pub fn free_space(folder: &Path) -> u64 {
    #[cfg(windows)]
    {
        let mut free = 0;
        let good = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide(folder).as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        return if good != 0 { free } else { 0 };
    }
    #[cfg(not(windows))]
    { let _ = folder; 0 }
}

/// Bytes of memory that this computer has.
pub fn memory() -> u64 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut about = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..std::mem::zeroed() };
        return if GlobalMemoryStatusEx(&mut about) != 0 { about.ullTotalPhys } else { 0 };
    }
    #[cfg(not(windows))]
    0
}

/// Whether files can be made in a folder. Program Files says no without the rights of an administrator.
pub fn can_write(folder: &Path) -> bool {
    let path = folder.join(format!(".nyxara_{}", nyxara_manager::util::token(8)));
    File::create(&path).is_ok() && std::fs::remove_file(&path).is_ok()
}

/// The version that a program carries in itself, such as 1.2.3.4. Empty when it has none.
pub fn file_version(path: &Path) -> String {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
        let name = wide(path);
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return String::new();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return String::new();
        }
        let (mut found, mut length) = (std::ptr::null_mut(), 0);
        if VerQueryValueW(data.as_ptr().cast(), wide("\\").as_ptr(), &mut found, &mut length) == 0 || (length as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
            return String::new();
        }
        let info = &*found.cast::<VS_FIXEDFILEINFO>();
        let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
        format!("{}.{}.{}.{}", high >> 16, high & 0xFFFF, low >> 16, low & 0xFFFF)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        String::new()
    }
}

pub fn steam_folders() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        [(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"), (HKEY_CURRENT_USER, r"SOFTWARE\Valve\Steam", "SteamPath")].into_iter()
            .filter_map(|(hive, key, name)| winreg::RegKey::predef(hive).open_subkey(key).ok()?.get_value::<String, _>(name).ok()).map(PathBuf::from).collect()
    }
    #[cfg(not(windows))]
    [".steam/steam", ".local/share/Steam"].map(|name| nyxara_manager::util::home().join(name)).to_vec()
}

/// Where Windows says that programs with one of these words in their name are installed.
pub fn install_places(words: &[&str]) -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut places = Vec::new();
    if env_path("NYXARA_PROGRAM").is_some() {
        return places;                                   // a test, which must not find the launchers of this computer
    }
    #[cfg(windows)]
    for hive in [winreg::enums::HKEY_CURRENT_USER, winreg::enums::HKEY_LOCAL_MACHINE] {
        let Ok(top) = winreg::RegKey::predef(hive).open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall") else { continue };
        for name in top.enum_keys().flatten().filter(|name| words.iter().any(|word| name.to_lowercase().contains(word))) {
            let place: String = top.open_subkey(name).and_then(|key| key.get_value("InstallLocation")).unwrap_or_default();
            let place = place.trim_matches('"');
            if !place.is_empty() {
                places.extend([PathBuf::from(place), Path::new(place).join("bin")]);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = words;
    places
}

/// Fixed drives of this computer. Network and removable ones are left alone.
pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    return ('A'..='Z').map(|letter| format!("{letter}:\\")).filter(|name| unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide(name).as_ptr()) } == 3).map(PathBuf::from).collect();
    #[cfg(not(windows))]
    Vec::new()
}

/// Whether another program has the file open for writing. Windows says so when it is opened with others allowed to read only.
pub fn being_written(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        File::options().read(true).share_mode(1).open(path).is_err_and(|error| error.raw_os_error() == Some(32))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Whether two paths are the same file under two names.
pub fn same_file(one: &Path, two: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
        let number = |path: &Path| {
            let file = File::open(path).ok()?;
            let mut about: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            (unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut about) } != 0).then_some((about.dwVolumeSerialNumber, about.nFileIndexHigh, about.nFileIndexLow))
        };
        number(one).is_some_and(|first| number(two) == Some(first))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        let number = |path: &Path| path.metadata().ok().map(|about| (about.dev(), about.ino()));
        number(one).is_some_and(|first| number(two) == Some(first))
    }
}

/// How many names a file has on its drive.
pub fn names_of(path: &Path) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
        let Ok(file) = File::open(path) else { return 1 };
        let mut about: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut about) } == 0 { 1 } else { about.nNumberOfLinks }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        path.metadata().map_or(1, |about| about.nlink() as u32)
    }
}

/// Make a link to a file. Windows needs its developer mode or the rights of an administrator for it.
pub fn symlink(file: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(file, link);
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(file, link)
}

/// The version of Windows, for reports.
pub fn system_name() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
        let mut about: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
        about.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        if unsafe { windows_sys::Wdk::System::SystemServices::RtlGetVersion(&mut about) } == 0 {
            let name = if about.dwBuildNumber >= 22000 { 11 } else { about.dwMajorVersion };     // Windows 11 still calls itself 10.0
            return format!("Windows {name} ({}.{}.{})", about.dwMajorVersion, about.dwMinorVersion, about.dwBuildNumber);
        }
    }
    std::env::consts::OS.into()
}
