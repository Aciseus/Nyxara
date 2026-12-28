//! Files and folders. An error always says which file it is about, and what to do when another program holds it.

use nyxara_core::error::Result;
use std::fmt;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Something on the disk could not be done.
#[derive(Debug)]
pub struct Trouble {
    pub path: PathBuf,
    pub source: io::Error,
}

impl Trouble {
    /// Another program has the file open, or Windows protects it.
    pub fn is_refused(&self) -> bool {
        refused(&self.source)
    }
}

pub fn refused(error: &io::Error) -> bool {
    error.kind() == ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

impl fmt::Display for Trouble {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        if self.is_refused() {
            let name = self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy();
            return write!(out, "Windows does not let Nyxara change {name}. The game or another program may be using it. Close it, then try again.");
        }
        write!(out, "{}: {}", self.source, self.path.display())
    }
}

impl std::error::Error for Trouble {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Gives an error of the system the path it is about.
pub trait About<T> {
    fn about(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> About<T> for io::Result<T> {
    fn about(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|source| Trouble { path: path.as_ref().to_path_buf(), source }.into())
    }
}

/// The error of the system that lies behind this one.
pub fn cause(error: &nyxara_core::error::Error) -> Option<&io::Error> {
    error.chain().find_map(|one| one.downcast_ref::<Trouble>().map(|trouble| &trouble.source).or_else(|| one.downcast_ref::<io::Error>()))
}

pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    fs::read(&path).about(path)
}

pub fn read_text(path: impl AsRef<Path>) -> Result<String> {
    Ok(String::from_utf8_lossy(&read(path)?).into_owned())
}

/// The first bytes of a file.
pub fn head(path: impl AsRef<Path>, most: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(&path).and_then(|file| file.take(most).read_to_end(&mut data)).about(path)?;
    Ok(data)
}

pub fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    fs::write(&path, data).about(path)
}

/// Write a file, and make the folders it lies in.
pub fn write_in(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    make_parent(&path)?;
    write(path, data)
}

pub fn make_dir(path: impl AsRef<Path>) -> Result<()> {
    fs::create_dir_all(&path).about(path)
}

pub fn make_parent(path: impl AsRef<Path>) -> Result<()> {
    path.as_ref().parent().map_or(Ok(()), make_dir)
}

pub fn about(path: impl AsRef<Path>) -> Result<Metadata> {
    fs::metadata(&path).about(path)
}

pub fn size(path: impl AsRef<Path>) -> Result<u64> {
    Ok(about(path)?.len())
}

/// Copy a file with its date, and make the folders it goes into.
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    make_parent(&to)?;
    let kept = to.as_ref().symlink_metadata().is_ok();
    fs::copy(&from, &to).map_err(|error| if kept { (error, to.as_ref()) } else { (error, from.as_ref()) }).or_else(|(error, path)| Err(error).about(path))?;
    let date = about(&from)?.modified();
    if let Ok(date) = date {                             // `fs::copy` keeps it on Windows; elsewhere it does not
        let _ = File::options().write(true).open(&to).and_then(|file| file.set_modified(date));
    }
    Ok(())
}

/// Rename a file or folder. What is there already is replaced, if it is a file.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    fs::rename(&from, &to).about(from)
}

/// Move a file or folder, also to another drive.
pub fn shift(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(error) if refused(&error) => Err(error).about(from),
        Err(_) if from.is_dir() => copy_tree(from, to).and_then(|()| remove_tree(from)),
        Err(_) => copy(from, to).and_then(|()| remove(from)),
    }
}

pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    make_dir(to)?;
    for one in list(from)? {
        let target = to.join(name(&one));
        if one.is_dir() { copy_tree(&one, &target)? } else { copy(&one, &target)? }
    }
    Ok(())
}

/// Delete a file. It is fine if there is none.
pub fn remove(path: impl AsRef<Path>) -> Result<()> {
    match fs::remove_file(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result.about(path),
    }
}

/// Delete a folder with everything in it. It is fine if there is none.
pub fn remove_tree(path: impl AsRef<Path>) -> Result<()> {
    match fs::remove_dir_all(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result.about(path),
    }
}

/// What lies in a folder, by name.
pub fn list(folder: impl AsRef<Path>) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = fs::read_dir(&folder).about(&folder)?.flatten().map(|one| one.path()).collect();
    found.sort();
    Ok(found)
}

pub fn is_empty(folder: impl AsRef<Path>) -> bool {
    fs::read_dir(folder).is_ok_and(|mut all| all.next().is_none())
}

/// Every file below a folder, by path. Links to other folders are not followed.
pub fn walk(folder: impl AsRef<Path>) -> Vec<PathBuf> {
    let (mut found, mut open) = (Vec::new(), vec![folder.as_ref().to_path_buf()]);
    while let Some(folder) = open.pop() {
        for one in fs::read_dir(folder).into_iter().flatten().flatten() {
            match one.file_type() {
                Ok(kind) if kind.is_dir() => open.push(one.path()),
                Ok(_) => found.push(one.path()),
                Err(_) => {}
            }
        }
    }
    found.sort();
    found
}

/// Every folder below a folder, the outer ones first.
pub fn folders(folder: impl AsRef<Path>) -> Vec<PathBuf> {
    let (mut found, mut at) = (Vec::new(), 0);
    let below = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten().filter(|one| one.file_type().is_ok_and(|kind| kind.is_dir())).map(|one| one.path()).collect::<Vec<_>>();
    found.extend(below(folder.as_ref()));
    while at < found.len() {
        let more = below(&found[at]);
        found.extend(more);
        at += 1;
    }
    found
}

pub fn name(path: impl AsRef<Path>) -> String {
    path.as_ref().file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn stem(path: impl AsRef<Path>) -> String {
    path.as_ref().file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// `.dll`: the ending of a name, in small letters, with its dot. Nothing for a name without one.
pub fn ending(path: impl AsRef<Path>) -> String {
    path.as_ref().extension().map(|one| format!(".{}", one.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// The same path with another name at its end.
pub fn with_name(path: &Path, name: impl AsRef<str>) -> PathBuf {
    path.with_file_name(name.as_ref())
}

/// The path of a file below a folder, with `/` between its parts.
pub fn below(path: &Path, folder: &Path) -> String {
    path.strip_prefix(folder).unwrap_or(path).components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// When a file was changed, in nanoseconds since 1970.
pub fn changed(about: &Metadata) -> i64 {
    about.modified().ok().and_then(|date| date.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_nanos() as i64)
}

pub fn is_link(path: impl AsRef<Path>) -> bool {
    path.as_ref().symlink_metadata().is_ok_and(|about| about.file_type().is_symlink())
}

/// Whether a folder is one that only points to another folder, of the kind that needs no rights to make.
pub fn is_junction(path: impl AsRef<Path>) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        path.as_ref().symlink_metadata().is_ok_and(|about| about.file_attributes() & 0x400 != 0 && !about.file_type().is_symlink())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// A folder for things that are only needed for a moment. It goes with everything in it when this is dropped.
pub struct Box(PathBuf);

impl Box {
    pub fn new(inside: &Path, prefix: &str) -> Result<Self> {
        make_dir(inside)?;
        let path = inside.join(format!("{prefix}{}", nyxara_manager::util::token(10)));
        fs::create_dir(&path).about(&path)?;
        Ok(Self(path))
    }

    /// Keep the folder.
    pub fn keep(self) -> PathBuf {
        std::mem::ManuallyDrop::new(self).0.clone()
    }
}

impl std::ops::Deref for Box {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Box {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
