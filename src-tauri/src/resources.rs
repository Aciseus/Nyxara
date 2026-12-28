//! The files that others read from the disk: the loader for changed archives, the profile of the launcher and the notices. They are in
//! the program itself, and are put into Nyxara's own folder when they are not there yet.

use nyxara_manager::{config, disk, util};
use std::path::PathBuf;

const FILES: [(&str, &[u8]); 3] = [
    ("nyxara_mods.dll", include_bytes!("../../assets/nyxara_mods.dll")), ("scarlett.json", include_bytes!("../../assets/scarlett.json")),
    ("THIRD_PARTY_NOTICES.txt", include_bytes!("../../assets/THIRD_PARTY_NOTICES.txt")),
];

/// Each set of files has a folder of its own, so a window and a helper of different versions never mix them up.
fn folder() -> PathBuf {
    let marks: String = FILES.iter().map(|(name, data)| format!("{name}{}", util::sha256(data))).collect();
    config::own_folder().join("runtime").join(&util::sha256(marks)[..12])
}

pub fn unpack() {
    if cfg!(debug_assertions) {
        return;                                          // while Nyxara is being developed they are in assets
    }
    let home = folder();
    for (name, data) in FILES {
        let file = home.join(name);
        if disk::size(&file).ok() == Some(data.len() as u64) && disk::read(&file).is_ok_and(|there| there == data) { continue; }
        // another Nyxara may be writing the same file, so it appears at once or not at all
        let part = home.join(format!("{name}.{}", std::process::id()));
        if disk::write_in(&part, data).and_then(|_| disk::rename(&part, &file)).is_err() { let _ = disk::remove(&part); }
    }
    for old in disk::list(home.parent().unwrap_or(&home)).unwrap_or_default().into_iter().filter(|old| *old != home) {
        let _ = disk::remove_tree(old);                  // of the version before
    }
    let _ = config::RESOURCES.set(home);
}
