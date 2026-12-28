//! The cipher of the game's archives: AES-256, done with the lookup tables of the game's own program.
//!
//! A block is worked on as 16 bytes, four to a column. Each byte of a new column brings in one table,
//! looked up by one byte of the old block; which table and which byte differs between the two directions
//! and is written down once for each (`Route`).

use nyxara_core::exe::{Key, TableSet};
use std::iter::once;
use std::ops::Range;

/// For each byte of the new block: the table it brings in, and the byte of the old block to look up.
type Route = [(usize, usize); 16];

const fn route(tables: usize, columns: usize) -> Route {
    let mut all = [(0, 0); 16];
    let mut at = 0;
    while at < 16 {
        let (column, row) = (at / 4, at % 4);
        all[at] = ((4 * column + tables * row) % 16, (column + columns * row) % 4 * 4 + row);
        at += 1;
    }
    all
}

pub(crate) const DECRYPT: Route = route(13, 3);
pub(crate) const ENCRYPT: Route = route(5, 1);

fn block(tables: &TableSet, key: &Key, route: &Route, block: [u8; 16]) -> [u8; 16] {
    let (start, rounds) = key.words[..56].split_at(4);
    let mut state: [u8; 16] = std::array::from_fn(|at| tables.input[at][block[at] as usize] ^ start[at / 4].to_be_bytes()[at % 4]);
    for words in rounds.chunks_exact(4) {
        let mut next = [0; 16];
        for ((column, from), word) in next.chunks_exact_mut(4).zip(route.chunks_exact(4)).zip(words) {
            let sum = from.iter().fold(*word, |sum, &(table, byte)| sum ^ tables.mix[table][state[byte] as usize]);
            column.copy_from_slice(&sum.to_be_bytes());
        }
        state = next;
    }
    std::array::from_fn(|at| key.output[at][state[route[at].1] as usize])
}

/// Decrypts whole blocks that were chained (CBC): each was mixed with the encrypted one before it.
pub fn cbc_decrypt(tables: &TableSet, key: &Key, iv: &[u8; 16], data: &mut [u8]) {
    let mut before = u128::from_ne_bytes(*iv);
    for part in data.chunks_exact_mut(16) {
        let stored: [u8; 16] = (&*part).try_into().unwrap();
        let plain = u128::from_ne_bytes(block(tables, key, &DECRYPT, stored)) ^ before;
        part.copy_from_slice(&plain.to_ne_bytes());
        before = u128::from_ne_bytes(stored);
    }
}

/// The parts of a file of `len` bytes that are encrypted: its first `head` bytes, then `coded` bytes
/// after every `clear` ones, and its last `tail` bytes.
pub fn stripes(len: u64, [head, coded, clear, tail]: [u64; 4]) -> impl Iterator<Item = Range<u64>> {
    let head = head.min(len);
    let end = len.saturating_sub(tail).max(head);
    let striped = if coded == 0 { head..head } else { head..end };
    let middle = striped.step_by((coded + clear).max(1) as usize).map(move |at| at..end.min(at + coded));
    once(0..head).chain(middle).chain(once(end..len)).filter(|part| !part.is_empty())
}

/// Encrypts or decrypts (it is the same) the encrypted parts of a file: each block of 16 bytes is mixed
/// with the encrypted number of that block, counted from `iv`.
pub fn ctr_stripes(tables: &TableSet, key: &Key, iv: &[u8; 16], data: &mut [u8], layout: [u64; 4]) {
    let first = u128::from_be_bytes(*iv);
    for part in stripes(data.len() as u64, layout) {
        for number in part.start / 16..part.end.div_ceil(16) {
            let cover = block(tables, key, &ENCRYPT, first.wrapping_add(number.into()).to_be_bytes());
            let here = part.start.max(number * 16)..part.end.min(number * 16 + 16);
            for at in here {
                data[at as usize] ^= cover[at as usize % 16];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use aes::cipher::{BlockEncrypt, KeyInit};
    use nyxara_core::crypto::*;

    /// Tables of the game's shape that do plain AES-256 encryption with `key`, all taken from what the
    /// reference does to single blocks.
    fn standard(secret: &[u8; 32]) -> (TableSet, Key) {
        let double = |x: u8| x << 1 ^ (x >> 7) * 0x1B;
        // the S-box: the inverse by brute force, then the affine step
        let times = |mut a: u8, b: u8| (0..8).fold(0, |sum, n| { let sum = sum ^ if b >> n & 1 == 1 { a } else { 0 }; a = double(a); sum });
        let sbox: [u8; 256] = std::array::from_fn(|x| {
            let inverse = (0..=255).find(|&y| times(x as u8, y) == 1).unwrap_or(0);
            (1..5).fold(inverse ^ 0x63, |all, n| all ^ inverse.rotate_left(n))
        });
        let swap = |word: u32| u32::from_be_bytes(word.to_be_bytes().map(|b| sbox[b as usize]));
        let mut words = [0u32; 60];
        for (word, part) in words.iter_mut().zip(secret.chunks(4)) {
            *word = u32::from_be_bytes(part.try_into().unwrap());
        }
        for n in 8..60 {
            let last = words[n - 1];
            words[n] = words[n - 8] ^ match n % 8 {
                0 => swap(last.rotate_left(8)) ^ 1 << (23 + n / 8),
                4 => swap(last),
                _ => last,
            };
        }
        let mut mix = vec![[0; 256]; 16];
        for (at, (table, _)) in ENCRYPT.iter().enumerate() {
            mix[*table] = std::array::from_fn(|x| { let s = sbox[x]; u32::from_be_bytes([double(s), s, s, double(s) ^ s]).rotate_right(8 * (at as u32 % 4)) });
        }
        let output = (0..16).map(|at| std::array::from_fn(|x| sbox[x] ^ words[56 + at / 4].to_be_bytes()[at % 4])).collect();
        (TableSet { input: [std::array::from_fn(|x| x as u8); 16], mix }, Key { kind: 0, words, output })
    }

    #[test]
    fn the_tables_do_aes_256() {
        let secret: [u8; 32] = std::array::from_fn(|n| (n * 37 + 11) as u8);
        let (tables, key) = standard(&secret);
        let reference = aes::Aes256::new(&secret.into());
        let iv = [0xFF; 16]; // the count runs over at the second block
        let plain: Vec<u8> = (0..1000u32).map(|n| (n * n >> 3) as u8).collect();
        let layout = [40, 64, 100, 30];
        let mut data = plain.clone();
        ctr_stripes(&tables, &key, &iv, &mut data, layout);
        let coded: Vec<Range<u64>> = stripes(1000, layout).collect();
        for at in 0..1000u64 {
            let mut cover = u128::MAX.wrapping_add(u128::from(at / 16)).to_be_bytes().into();
            reference.encrypt_block(&mut cover);
            let expected = if coded.iter().any(|part| part.contains(&at)) { cover[at as usize % 16] } else { 0 };
            assert_eq!(data[at as usize] ^ plain[at as usize], expected, "byte {at}");
        }
    }

    #[test]
    fn the_encrypted_parts_of_a_file() {
        let parts = |len, layout| stripes(len, layout).map(|part| (part.start, part.end)).collect::<Vec<_>>();
        assert_eq!(parts(100, [10, 20, 30, 0]), [(0, 10), (10, 30), (60, 80)]);
        assert_eq!(parts(100, [10, 20, 30, 25]), [(0, 10), (10, 30), (60, 75), (75, 100)]);
        assert_eq!(parts(100, [0, 40, 0, 0]), [(0, 40), (40, 80), (80, 100)]);
        assert_eq!(parts(5, [10, 20, 30, 10]), [(0, 5)]);
        assert_eq!(parts(100, [10, 0, 0, 10]), [(0, 10), (90, 100)]);
    }
}
