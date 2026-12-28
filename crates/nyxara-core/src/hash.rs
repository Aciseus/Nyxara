//! An archive does not hold the names of its files, only two hashes of each: a long one that files are
//! found by, and a short one. Both are taken from the name in lowercase, without the ending that its
//! file type stands for.

/// The long hash of a name.
pub fn name64(name: &str) -> u64 {
    murmur(name.to_ascii_lowercase().as_bytes())
}

/// The short hash of a name, Bob Jenkins' one-at-a-time.
pub fn joaat(name: &str) -> u32 {
    let sum = name.bytes().fold(0u32, |sum, letter| {
        let sum = sum.wrapping_add(letter.to_ascii_lowercase().into()).wrapping_mul(0x401);
        sum ^ sum >> 6
    });
    let sum = sum.wrapping_mul(9);
    (sum ^ sum >> 11).wrapping_mul(0x8001)
}

/// The short hash with large and small letters told apart, which the members of game data and their choices have.
pub fn joaat_exact(name: &str) -> u32 {
    let sum = name.bytes().fold(0u32, |sum, letter| {
        let sum = sum.wrapping_add(letter.into()).wrapping_mul(0x401);
        sum ^ sum >> 6
    });
    let sum = sum.wrapping_mul(9);
    (sum ^ sum >> 11).wrapping_mul(0x8001)
}

/// The first half of Austin Appleby's MurmurHash3 in its 128 bit form for 64 bit machines, seed 0.
fn murmur(bytes: &[u8]) -> u64 {
    const A: u64 = 0x87C3_7B91_1142_53D5;
    const B: u64 = 0x4CF5_AD43_2745_937F;
    let stir = |word: u64, by: u64, turn: u32, then: u64| word.wrapping_mul(by).rotate_left(turn).wrapping_mul(then);
    let pair = |block: &[u8; 16]| {
        let both = u128::from_le_bytes(*block);
        (stir(both as u64, A, 31, B), stir((both >> 64) as u64, B, 33, A))
    };
    let (mut low, mut high) = (0u64, 0u64);
    let blocks = bytes.chunks_exact(16);
    let rest = blocks.remainder();
    for block in blocks {
        let (first, second) = pair(block.try_into().unwrap());
        low = (low ^ first).rotate_left(27).wrapping_add(high).wrapping_mul(5).wrapping_add(0x52DC_E729);
        high = (high ^ second).rotate_left(31).wrapping_add(low).wrapping_mul(5).wrapping_add(0x3849_5AB5);
    }
    // what is left over counts as a block filled up with zeros, which only goes in
    let mut last = [0; 16];
    last[..rest.len()].copy_from_slice(rest);
    let (first, second) = pair(&last);
    let len = bytes.len() as u64;
    low ^= first ^ len;
    high ^= second ^ len;
    low = low.wrapping_add(high);
    high = high.wrapping_add(low);
    settle(low).wrapping_add(settle(high))
}

/// Spreads every bit over the whole word.
fn settle(word: u64) -> u64 {
    let word = [0xFF51_AFD7_ED55_8CCD, 0xC4CE_B9FE_1A85_EC53].iter().fold(word, |word: u64, by| (word ^ word >> 33).wrapping_mul(*by));
    word ^ word >> 33
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::*;

    #[test]
    fn known_hashes() {
        assert_eq!(joaat("adder"), 0xB779_A091);
        assert_eq!(joaat("ADDER"), joaat("adder"));
        assert_eq!(murmur(b""), 0);
        assert_eq!(murmur(b"The quick brown fox jumps over the lazy dog"), 0xE34B_BC7B_BC07_1B6C);
        assert_eq!(name64("Data/Handling"), name64("data/handling"));
    }
}
