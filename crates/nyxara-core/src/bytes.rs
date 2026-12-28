//! Little-endian numbers in a file's bytes. A place past the end is an error, not a panic.

use nyxara_core::error::{Context, Result};

pub trait Numbers {
    fn part<const N: usize>(&self, at: usize) -> Result<[u8; N]>;

    fn u16_at(&self, at: usize) -> Result<u16> {
        self.part(at).map(u16::from_le_bytes)
    }

    fn u32_at(&self, at: usize) -> Result<u32> {
        self.part(at).map(u32::from_le_bytes)
    }

    fn u64_at(&self, at: usize) -> Result<u64> {
        self.part(at).map(u64::from_le_bytes)
    }
}

impl Numbers for [u8] {
    fn part<const N: usize>(&self, at: usize) -> Result<[u8; N]> {
        let found = self.get(at..).and_then(|rest| rest.first_chunk());
        found.copied().with_context(|| format!("0x{at:X} is past the end (0x{:X} bytes)", self.len()))
    }
}

/// Adds zeros until the length is a multiple of `to`.
pub fn pad(bytes: &mut Vec<u8>, to: usize) {
    bytes.resize(bytes.len().next_multiple_of(to), 0);
}
