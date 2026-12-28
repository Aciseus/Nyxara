//! Encrypts the table of contents of a rebuilt archive, as the game's own archives have it.
//!
//! The executable only holds what decrypts one. The way back follows from the same tables. In a round
//! every word is the sum (XOR) of four table entries, and a table's entries are a fixed word plus some
//! of eight steps, the byte looked up saying which. The four tables behind a word have 32 steps between
//! them, as many as the word has bits, so only one choice of steps gives it: the 32 x 32 bits are turned
//! around once, and four lookups then tell the four bytes.

use nyxara_core::bytes::Numbers;
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::exe::{Exe, Key, TableSet, FOR_TABLES};
use nyxara_core::table::{own_key, Header, HEADER};

type Bytes = [[u8; 256]; 16];

/// The way back through one word of a round.
struct Word {
    /// the four tables' entries for the byte 0, added up
    fixed: u32,
    /// for each byte of the word, the steps it stands for: eight bits a table
    steps: [[u32; 256]; 4],
    /// for each table, the byte whose entry is made of these steps
    byte: [[u8; 256]; 4],
}

impl Word {
    fn new(tables: [&[u32; 256]; 4]) -> Option<Word> {
        let mut steps = Vec::with_capacity(32);
        let mut byte = [[0; 256]; 4];
        for (table, byte) in tables.iter().zip(&mut byte) {
            // every sum of the steps found so far; bit n of its place says whether step n is in it
            let mut sums = vec![0u32];
            for entry in table.iter() {
                let step = entry ^ table[0];
                if !sums.contains(&step) {
                    if sums.len() == 256 {
                        return None;
                    }
                    steps.push(step);
                    sums.extend(sums.clone().iter().map(|sum| sum ^ step));
                }
            }
            if sums.len() != 256 {
                return None;
            }
            for (sum, byte) in sums.iter().zip(byte) {
                *byte = table.iter().position(|entry| entry ^ table[0] == *sum)? as u8;
            }
        }
        // a line for each bit of the word: the steps that touch it (low half) and the bit itself (high
        // half); with the low half brought down to one step, the high half has the bits that decide it
        let mut lines: [u64; 32] = std::array::from_fn(|bit| {
            steps.iter().enumerate().fold(1 << (32 + bit), |line, (n, step)| line | u64::from(step >> bit & 1) << n)
        });
        for n in 0..32 {
            let found = (n..32).find(|&k| lines[k] >> n & 1 == 1)?;
            lines.swap(n, found);
            let this = lines[n];
            for (k, line) in lines.iter_mut().enumerate() {
                if k != n && *line >> n & 1 == 1 {
                    *line ^= this;
                }
            }
        }
        let decide = |word: u32| (0..32).fold(0, |all, n| all | (((lines[n] >> 32) as u32 & word).count_ones() & 1) << n);
        Some(Word {
            fixed: tables.iter().fold(0, |sum, table| sum ^ table[0]),
            steps: std::array::from_fn(|place| std::array::from_fn(|value| decide((value as u32) << (8 * place)))),
            byte,
        })
    }

    fn bytes(&self, word: u32) -> [u8; 4] {
        let parts = (word ^ self.fixed).to_le_bytes();
        let steps = (0..4).fold(0, |all, k| all ^ self.steps[k][parts[k] as usize]).to_le_bytes();
        std::array::from_fn(|k| self.byte[k][steps[k] as usize])
    }
}

fn turned<'a>(tables: impl IntoIterator<Item = &'a [u8; 256]>) -> Bytes {
    let mut back = [[0; 256]; 16];
    for (table, back) in tables.into_iter().zip(&mut back) {
        for (from, &to) in table.iter().enumerate() {
            back[to as usize] = from as u8;
        }
    }
    back
}

/// The way back through the tables that decrypt.
struct Back {
    first: Bytes,
    words: Vec<Word>,
}

/// The column that row `r` of column `c` is taken from in a decrypting round.
fn from(c: usize, r: usize) -> usize {
    (c + 3 * r) % 4
}

impl Back {
    fn new(t: &TableSet) -> Result<Back> {
        let words = (0..4).map(|c| Word::new(std::array::from_fn(|r| &t.mix[(4 * c + 13 * r) % 16]))).collect::<Option<_>>();
        Ok(Back { first: turned(&t.input), words: words.context("the executable's cipher tables have no way back")? })
    }

    /// Encrypts whole blocks so that `crypto::cbc_decrypt` with the same key and IV gives them back.
    fn encrypt(&self, key: &Key, iv: &[u8; 16], data: &mut [u8]) {
        let last = turned(&key.output);
        let mut before = u128::from_ne_bytes(*iv);
        for part in data.chunks_exact_mut(16) {
            let plain = u128::from_ne_bytes((&*part).try_into().unwrap()) ^ before;
            let block = self.block(key, &last, &plain.to_ne_bytes());
            part.copy_from_slice(&block);
            before = u128::from_ne_bytes(block);
        }
    }

    fn block(&self, key: &Key, last: &Bytes, block: &[u8; 16]) -> [u8; 16] {
        let mut state = [[0u8; 4]; 4];
        for (i, &b) in block.iter().enumerate() {
            state[from(i / 4, i % 4)][i % 4] = last[i][b as usize];
        }
        for add in key.words[4..56].chunks_exact(4).rev() {
            let mut earlier = [[0u8; 4]; 4];
            for (c, word) in self.words.iter().enumerate() {
                for (r, b) in word.bytes(u32::from_be_bytes(state[c]) ^ add[c]).into_iter().enumerate() {
                    earlier[from(c, r)][r] = b;
                }
            }
            state = earlier;
        }
        let words: [[u8; 4]; 4] = std::array::from_fn(|c| (u32::from_be_bytes(state[c]) ^ key.words[c]).to_be_bytes());
        std::array::from_fn(|i| self.first[i][words[i / 4][i % 4] as usize])
    }
}

/// Encrypts `table` (header and all) as its header says, each part on its own: what `Table::open` undoes.
/// `block` is the first encrypted block of the archive that the table comes from, which shows what the
/// first part has to be mixed with.
pub fn table(exe: &Exe, block: &[u8; 16], table: &mut [u8]) -> Result<()> {
    let header = Header(table.part(0)?);
    if header.cipher() == 0 {
        return Ok(());
    }
    let [first, rest @ ..] = header.sealed()?;
    ensure!(first.start == HEADER && header.size() == table.len(), "the table does not end where its header says");
    let main = exe.key(header.first_key()?, FOR_TABLES)?;
    let mix = exe.first_mix(header.cipher() >> 1, main, block)?;
    let back = Back::new(exe.decrypting())?;
    if let Some((number, mix)) = own_key(table, &header)? {
        for part in rest {
            back.encrypt(exe.key(number, FOR_TABLES)?, &mix, &mut table[part]);
        }
    }
    back.encrypt(main, &mix, &mut table[first]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use nyxara_core::crypto::cbc_decrypt;
    use nyxara_core::rpf::Archive;
    use nyxara_core::seal::*;

    /// Numbers that look random and are the same in every run.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (self.0 >> 33) as u32
        }

        fn shuffled(&mut self) -> [u8; 256] {
            let mut all: [u8; 256] = std::array::from_fn(|i| i as u8);
            for i in (1..256).rev() {
                all.swap(i, self.next() as usize % (i + 1));
            }
            all
        }

        /// Made-up tables of the game's shape.
        fn tables(&mut self) -> TableSet {
            let mut t = vec![[0u32; 256]; 16];
            for c in 0..4 {
                // 32 independent steps: the single bits, added to one another over and over
                let mut steps: [u32; 32] = std::array::from_fn(|n| 1 << n);
                for _ in 0..400 {
                    let (a, b) = (self.next() as usize % 32, self.next() as usize % 32);
                    if a != b {
                        steps[a] ^= steps[b];
                    }
                }
                for r in 0..4 {
                    let (fixed, order) = (self.next(), self.shuffled());
                    t[(4 * c + 13 * r) % 16] = std::array::from_fn(|x| (0..8).filter(|n| order[x] >> n & 1 == 1).fold(fixed, |w, n| w ^ steps[8 * r + n]));
                }
            }
            TableSet { input: std::array::from_fn(|_| self.shuffled()), mix: t }
        }

        fn key(&mut self) -> Key {
            Key { kind: FOR_TABLES, words: std::array::from_fn(|_| self.next()), output: (0..16).map(|_| self.shuffled()).collect() }
        }
    }

    #[test]
    fn what_is_encrypted_decrypts_again() {
        let mut dice = Dice(7);
        for _ in 0..3 {
            let (tables, key) = (dice.tables(), dice.key());
            let iv: [u8; 16] = std::array::from_fn(|_| dice.next() as u8);
            let plain: Vec<u8> = (0..16 * 300).map(|_| dice.next() as u8).collect();
            let mut data = plain.clone();
            Back::new(&tables).unwrap().encrypt(&key, &iv, &mut data);
            assert!(data.chunks(16).zip(plain.chunks(16)).all(|(a, b)| a != b));
            cbc_decrypt(&tables, &key, &iv, &mut data);
            assert_eq!(data, plain);
        }
    }

    #[test]
    fn tables_without_a_way_back_are_refused() {
        let mut tables = Dice(8).tables();
        tables.mix[5][1] = tables.mix[5][0];
        assert!(Back::new(&tables).is_err());
    }

    /// The tables of contents of the game, decrypted and encrypted again: every byte is as it was.
    #[test]
    #[ignore = "needs NYXARA_GAME_DIR"]
    fn the_games_tables_of_contents_come_out_as_they_went_in() {
        let Some(folder) = std::env::var_os("NYXARA_GAME_DIR").map(std::path::PathBuf::from) else { return };
        let exe = Exe::load(&folder.join("game_scarlett_master.exe")).unwrap();
        let (mut folders, mut left, mut count) = (vec![folder], Vec::new(), 0);
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()) {
                match path.extension() {
                    _ if path.is_dir() => folders.push(path),
                    Some(ending) if ending == "rpf" => left.push(Archive::open(&exe, &path).unwrap()),
                    _ => {}
                }
            }
        }
        while let Some(archive) = left.pop() {
            let stored = archive.source.bytes(archive.start, archive.header.size()).unwrap();
            let mut plain = archive.table(&exe).unwrap().bytes;
            assert!(archive.header.cipher() != 0 && plain != stored, "{} is not encrypted", archive.label);
            table(&exe, &stored.part(HEADER).unwrap(), &mut plain).unwrap();
            assert!(plain == stored, "{} gets another table of contents", archive.label);
            let inner = archive.entries.iter().enumerate().filter(|(_, entry)| archive.is_archive(entry));
            left.extend(inner.map(|(number, entry)| archive.nested(&exe, entry, &number.to_string()).unwrap()));
            count += 1;
        }
        println!("{count} tables of contents are the same");
        assert!(count > 0);
    }
}
