//! Reading and changing the memory of the program that the loader is in. An address that leads nowhere is an answer, not
//! a crash.

use std::ffi::c_void;
use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Fills `into` from `address`. False if not all of it can be read.
pub fn read(address: usize, into: &mut [u8]) -> bool {
    let mut length = 0;
    let done = unsafe { ReadProcessMemory(GetCurrentProcess(), address as *const c_void, into.as_mut_ptr().cast(), into.len(), &mut length) };
    done != 0 && length == into.len()
}

/// The address that is written at `address`, unless it is 0.
pub fn pointer(address: usize) -> Option<usize> {
    let mut bytes = [0; size_of::<usize>()];
    read(address, &mut bytes).then(|| usize::from_le_bytes(bytes)).filter(|&pointer| pointer != 0)
}

/// Lets `change` write to `length` bytes of code.
pub fn with_code_open<T>(address: usize, length: usize, change: impl FnOnce() -> T) -> Option<T> {
    let (place, mut before, mut unused) = (address as *const c_void, 0, 0);
    unsafe {
        if VirtualProtect(place, length, PAGE_EXECUTE_READWRITE, &mut before) == 0 {
            return None;
        }
        let answer = change();
        VirtualProtect(place, length, before, &mut unused);
        FlushInstructionCache(GetCurrentProcess(), place, length);
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use nyxara_mods::memory::*;

    #[test]
    fn reads_only_what_is_there() {
        let (number, mut bytes) = (0x1122_3344_5566_7788_usize, [0; 4]);
        let address = &raw const number as usize;
        assert!(read(address, &mut bytes) && bytes == [0x88, 0x77, 0x66, 0x55]);
        assert_eq!(pointer(address), Some(number));
        assert!(!read(16, &mut bytes));
        assert_eq!(pointer(16), None);
        let nothing = 0_usize;
        assert_eq!(pointer(&raw const nothing as usize), None);
        assert_eq!(with_code_open(16, 1, || ()), None);
    }
}
