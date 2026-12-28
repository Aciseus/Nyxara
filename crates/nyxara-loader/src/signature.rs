//! The game checks who made an archive before it takes it. A changed archive still has the signature of the old one, and
//! nobody but the game's makers can give it a new one. So the game is made to skip this check, in memory only.

use nyxara_mods::image::Image;
use nyxara_mods::journal::note;
use nyxara_mods::memory;

/// How the game decides whether to check. Bit 0 at `[rdx+8]` says that a device is trusted:
/// `mov al,[rdx+8]; test al,1; sete dl; jmp`. With 0 in `dl` it does not check.
const DECIDES: [u8; 5] = [0x8A, 0x42, 0x08, 0xA8, 0x01];
/// `sete dl`
const IF_NOT_TRUSTED: [u8; 3] = [0x0F, 0x94, 0xC2];
/// `mov dl,0; nop`
const NEVER: [u8; 3] = [0xB2, 0x00, 0x90];
const JUMP: u8 = 0xE9;

pub fn switch_off(base: usize) {
    match place(base).and_then(|place| change(base + place as usize)) {
        Ok(true) => note!("the game takes archives with any signature"),
        Ok(false) => note!("another program has already seen to it that the game takes archives with any signature"),
        Err(problem) => note!("the game will refuse changed archives: {problem}"),
    }
}

/// Where the game decides. Another program may have changed what it does there already.
fn place(base: usize) -> Result<u32, String> {
    let wanted: Vec<_> = DECIDES.into_iter().map(Some).chain([None; 3]).chain([Some(JUMP)]).collect();
    match Image::in_memory(base).map(|image| image.find_code(&wanted)).as_deref() {
        Some(&[place]) => Ok(place),
        found => Err(format!("where it checks signatures was not found ({} places)", found.map_or(0, <[u32]>::len))),
    }
}

/// Returns whether anything had to be changed.
fn change(address: usize) -> Result<bool, String> {
    let (address, mut now) = (address + DECIDES.len(), [0; 3]);
    if !memory::read(address, &mut now) {
        return Err("its code cannot be read".into());
    }
    if now != IF_NOT_TRUSTED {
        return Ok(false);
    }
    let write = || unsafe { std::ptr::copy_nonoverlapping(NEVER.as_ptr(), address as *mut u8, NEVER.len()) };
    memory::with_code_open(address, NEVER.len(), write).ok_or("Windows does not let its code be changed")?;
    Ok(true)
}
