//! What the tests of all crates share: folders that go away again, small archives, and the player's own game.

use nyxara_core::context::Ctx;
use nyxara_core::exe::Exe;
use nyxara_core::hash::{joaat, name64};
use nyxara_core::rpf::{Archive, Chunk};
use nyxara_core::table::{NAME, PLACE, RESOURCE_PLACE, SHORT_HASH};
use nyxara_core::write;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder for a test, which goes away again.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static NUMBER: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!("nyxara-test-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder).unwrap();
        Folder(folder)
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A game in which 0 is the type of archives and the others are unknown.
pub fn ctx() -> Ctx {
    Ctx::new(Exe::with_exts(&["rpf"]))
}

/// An archive in the clear that can have resources, too: its table, then the files as they are, each with its name, the type of a
/// resource, its bytes and the length of its first block, 0 for a plain file. Not more than 250 of them.
pub fn plain_archive(mut files: Vec<(&str, Option<u8>, Vec<u8>, u64)>) -> Vec<u8> {
    files.sort_by_key(|file| name64(file.0));
    let count = files.len();
    let columns = [(PLACE, 24usize), (NAME, 8), (RESOURCE_PLACE, 20), (SHORT_HASH, 4)];
    let index = 0x40 + 24 * columns.len();
    let data = (index + 4 * count).next_multiple_of(8);
    let size = (data + 56 * count).next_multiple_of(16);
    let mut table = vec![0u8; size];
    table[..4].copy_from_slice(b"9FPR");
    for at in [4, 8] { table[at..at + 4].copy_from_slice(&(size as u32).to_le_bytes()); }
    (table[0x19], table[0x20], table[0x24], table[0x2C], table[0x2D]) = (b'z', 4, count as u8, 1, 0x0F);
    let mut starts = Vec::new();
    let mut end = 0;
    for (number, (hash, width)) in columns.iter().enumerate() {
        let at = 0x40 + 24 * number;
        table[at..at + 8].copy_from_slice(&hash.to_le_bytes());
        table[at + 8..at + 12].copy_from_slice(&(count as u32).to_le_bytes());
        table[at + 12..at + 16].copy_from_slice(&(end as u32).to_le_bytes());
        table[at + 16] = *width as u8;
        starts.push(data + end);
        end += width * count;
    }
    let mut body = Vec::new();
    for (number, (name, kind, bytes, first)) in files.iter().enumerate() {
        let place = (size + body.len()) as u64;
        body.extend(bytes);
        body.resize(body.len().next_multiple_of(16), 0);
        let stored = (size + body.len()) as u64 - place;
        let (own, none, is_resource) = (number as u8, 0xFF, *first > 0);
        table[index + 4 * number..][..4].copy_from_slice(&[if is_resource { none } else { own }, own, if is_resource { own } else { none }, own]);
        let mut put = |at: usize, bytes: &[u8]| table[at..at + bytes.len()].copy_from_slice(bytes);
        put(starts[1] + 8 * number, &name64(name).to_le_bytes());
        put(starts[3] + 4 * number, &joaat(name).to_le_bytes());
        if is_resource {
            let at = starts[2] + 20 * number;
            for (word, value) in [*first as u32, (stored - first) as u32, (stored >> 4) as u32, (place >> 4) as u32].iter().enumerate() { put(at + 4 * word, &value.to_le_bytes()); }
            put(at + 16, &[kind.unwrap_or_default()]);
        } else {
            let at = starts[0] + 24 * number;
            put(at, &(place >> 4).to_le_bytes());
            put(at + 5, &[0xFF]);
            put(at + 8, &(stored >> 4).to_le_bytes());
            put(at + 16, &(bytes.len() as u64).to_le_bytes());
        }
    }
    table.extend(body);
    table
}

/// An archive with these files. The name says the type.
pub fn archive(ctx: &Ctx, files: &[(&str, &[u8])]) -> Vec<u8> {
    with_columns(ctx, &[(NAME, 8), (PLACE, 24)], files)
}

/// The same with other columns in its table of contents.
pub fn with_columns(ctx: &Ctx, columns: &[(u64, u16)], files: &[(&str, &[u8])]) -> Vec<u8> {
    let folder = Folder::new();
    let empty = folder.0.join("empty.rpf");
    write::empty_archive(&empty, columns);
    if files.is_empty() {
        return std::fs::read(empty).unwrap();
    }
    let changes = files.iter().map(|(name, bytes)| {
        let (name, ty, hash32) = write::naming(&ctx.exe, name);
        write::Change { name, short: hash32, kind: ty, bytes: bytes.to_vec(), raw: ty == Some(0), first: None }
    }).collect();
    let mut out = Vec::new();
    write::rebuild(&ctx.exe, &Archive::open(&ctx.exe, &empty).unwrap(), changes, &mut out).unwrap();
    out
}

/// The player's own game, for tests that read it: the folder that NYXARA_GAME_DIR names.
pub fn game() -> Option<(PathBuf, Ctx)> {
    let folder = PathBuf::from(std::env::var_os("NYXARA_GAME_DIR")?);
    let exe = Exe::load(&folder.join("game_scarlett_master.exe")).unwrap();
    Some((folder, Ctx::new(exe)))
}

/// Calls `check` with the path, type and contents of every resource of these types in the game, and the length
/// of its first block. Only that block is unpacked, the rest is zeros: all of it would take many times as long.
pub fn virtual_blocks(types: &[u8], mut check: impl FnMut(&str, u8, &[u8], usize)) {
    let Some((folder, ctx)) = game() else { return };
    for archive in ctx.archives(&folder).unwrap() {
        for entry in archive.entries.iter().filter(|entry| entry.first > 0 && entry.cipher.is_none()) {
            let Some(ty) = entry.kind.filter(|ty| types.contains(ty)) else { continue };
            let packed: usize = entry.chunks.iter().map(Chunk::room).sum();
            let mut from = archive.start + entry.at + entry.stored - packed as u64;
            let mut contents = Vec::with_capacity(entry.size as usize);
            for chunk in &entry.chunks {
                let missing = (entry.first as usize).saturating_sub(contents.len()).min(chunk.unpacked as usize);
                if missing == 0 {
                    break;
                }
                let stored = archive.source.bytes(from, chunk.stored as usize).unwrap();
                match chunk.method {
                    Chunk::AS_IS => contents.extend(&stored[..missing]),
                    _ => assert_eq!(flate2::read::ZlibDecoder::new(&stored[..]).take(missing as u64).read_to_end(&mut contents).unwrap(), missing),
                }
                from += chunk.room() as u64;
            }
            contents.resize(entry.size as usize, 0);
            check(&format!("{}/{}", archive.label, ctx.name(entry)), ty, &contents, entry.first as usize);
        }
    }
}
