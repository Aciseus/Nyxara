//! The log file of Nyxara, `logs/app.log`. A full one makes room: the last three are kept.

use nyxara_manager::{disk, util};
use parking_lot::Mutex;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

const MOST: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warning,
    Error,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Info => "INFO",
            Kind::Warning => "WARNING",
            Kind::Error => "ERROR",
        }
    }

    /// What the page calls it.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Info => "info",
            Kind::Warning => "warn",
            Kind::Error => "error",
        }
    }

    /// A line the way the command line shows it.
    pub fn shown(self, text: &str) -> String {
        match self {
            Kind::Info => text.into(),
            Kind::Warning => format!("[WARN] {text}"),
            Kind::Error => format!("[ERROR] {text}"),
        }
    }
}

type Heard = Box<dyn Fn(Kind, &str) + Send + Sync>;

pub struct Log {
    path: PathBuf,
    file: Mutex<Option<File>>,
    heard: Mutex<Option<Heard>>,
}

fn numbered(path: &Path, number: u32) -> PathBuf {
    path.with_file_name(format!("{}.{number}", disk::name(path)))
}

impl Log {
    pub fn new(folder: &Path) -> Self {
        Self { path: folder.join("app.log"), file: Mutex::new(None), heard: Mutex::new(None) }
    }

    /// Who hears every line that is written.
    pub fn listen(&self, heard: impl Fn(Kind, &str) + Send + Sync + 'static) {
        *self.heard.lock() = Some(Box::new(heard));
    }

    pub fn write(&self, kind: Kind, text: &str) {
        {
            let mut file = self.file.lock();
            if disk::size(&self.path).is_ok_and(|size| size > MOST) {
                *file = None;                            // Windows does not rename a file that is open
                for number in (1..3).rev() {
                    let _ = std::fs::rename(numbered(&self.path, number), numbered(&self.path, number + 1));
                }
                let _ = std::fs::rename(&self.path, numbered(&self.path, 1));
            }
            if file.is_none() {
                *file = File::options().append(true).create(true).open(&self.path).ok();
            }
            if let Some(file) = file.as_mut() {          // a log that cannot be written must not stop anything
                let _ = file.write_all(format!("{} {} {text}\n", util::now("%Y-%m-%d %H:%M:%S,%3f"), kind.name()).as_bytes());
            }
        }
        if let Some(heard) = self.heard.lock().as_ref() {
            heard(kind, text);
        }
    }
}
