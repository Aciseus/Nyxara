//! Looks for mistakes in an archive, without the game: whether the game's makers signed it, whether its
//! files lie where they can, whether the game could load its resources, and whether known names fit both
//! hashes. If asked, every file is read as well.

use num_bigint::BigUint;
use nyxara_core::bytes::Numbers;
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::exe::{Exe, Rsa};
use nyxara_core::hash::joaat;
use nyxara_core::names::Names;
use nyxara_core::rpf::{Archive, Chunk, Entry};
use nyxara_core::table::SIGNATURE_CHUNK;
use rayon::prelude::*;
use sha2::{Digest, Sha256};

/// What a signed SHA-256 sum is introduced by (RFC 8017, 9.2, note 1).
const SHA_256: [u8; 19] = [0x30, 0x31, 0x30, 0x0D, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20];

/// Whether `signature` is the one that the owner of `key` makes for a message with this sum. Signing is
/// done on 0, 1, as many 255 as there is room for, 0, the introduction and the sum.
fn signs(key: &Rsa, signature: &[u8], sum: &[u8]) -> bool {
    let end = [&[0], &SHA_256[..], sum].concat();
    let Some(room) = key.modulus.len().checked_sub(end.len() + 2) else { return false };
    let whole = [&[0, 1], &vec![0xFF; room][..], &end].concat();
    let number = BigUint::from_bytes_be;
    number(signature).modpow(&number(&key.exponent), &number(&key.modulus)) == number(&whole)
}

/// Whether the archive's signature is right. It signs the sum of the sum of the table of contents, of which
/// only the first part is decrypted, without the archive's own number and the signature itself.
pub fn signed(exe: &Exe, archive: &Archive) -> Result<bool> {
    let table = archive.table(exe)?;
    let mut message = archive.source.bytes(archive.start, archive.header.size())?;
    if archive.header.cipher() != 0 {
        let [first, ..] = archive.header.sealed()?;
        message[first.clone()].copy_from_slice(&table.bytes[first]);
    }
    let chunk = table.chunks.iter().find(|chunk| chunk.id == SIGNATURE_CHUNK).context("it has no signature")?;
    let number = message[chunk.at.clone()].u16_at(2)?;
    let key = exe.signer(number.into()).with_context(|| format!("it is signed with a key the game does not have ({number})"))?;
    let place = chunk.at.start + 4..chunk.at.start + 4 + key.modulus.len();
    ensure!(place.end <= chunk.at.end, "its signature is cut short");
    let signature: Vec<u8> = message.drain(place).collect();
    message.drain(0x10..0x18);
    Ok(signs(key, &signature, &Sha256::digest(Sha256::digest(&message))))
}

/// Why the game could not load this resource, if so. From the sizes of its two blocks it sets aside up to
/// four pieces of memory, the even 64 KiB of each and what is left over, and fills them with the chunks in
/// turn. A piece has to end where a chunk ends.
pub fn placement(entry: &Entry) -> Option<String> {
    if entry.first == 0 || entry.chunks.is_empty() {
        return None;
    }
    let chunked: u64 = entry.chunks.iter().map(|chunk| chunk.room() as u64).sum();
    if entry.stored != chunked + 16 {
        return Some(format!("its chunks take {chunked} of its {} bytes, and there have to be 16 before them", entry.stored));
    }
    if entry.chunks.iter().any(|chunk| chunk.method == Chunk::AS_IS && chunk.stored != chunk.unpacked) {
        return Some("a chunk that is not compressed has another size than its contents".into());
    }
    let second = entry.size.saturating_sub(entry.first);
    let mut chunks = entry.chunks.iter().map(|chunk| u64::from(chunk.unpacked));
    for block in [entry.first, second] {
        for memory in [block & !0xFFFF, block & 0xFFFF] {
            let mut free = memory;
            while free > 0 {
                let Some(size) = chunks.next() else { return Some(format!("{free} bytes of its memory are left without a chunk")) };
                let Some(left) = free.checked_sub(size) else { return Some(format!("a chunk of {size} bytes does not fit the {free} left in its memory")) };
                free = left;
            }
        }
    }
    chunks.next().map(|size| format!("a chunk of {size} bytes has no memory left to go to"))
}

/// Mistakes in the table of contents, not counting the signature.
pub fn toc(names: &Names, archive: &Archive) -> Vec<String> {
    let called = |entry: &Entry| names.get(entry.name).map_or_else(|| format!("{:016x}", entry.name), str::to_string);
    let mut found = Vec::new();
    let mut files: Vec<&Entry> = archive.entries.iter().filter(|entry| entry.stored > 0).collect();
    files.sort_by_key(|entry| (entry.at, entry.stored));
    for pair in files.windows(2) {
        if pair[0].at + pair[0].stored > pair[1].at {
            found.push(format!("{} and {} lie on each other", called(pair[0]), called(pair[1])));
        }
    }
    for entry in files.iter().filter(|entry| entry.at + entry.stored > archive.len) {
        found.push(format!("{} goes past the end of the archive", called(entry)));
    }
    for entry in &archive.entries {
        found.extend(placement(entry).map(|why| format!("{}: the game could not load this: {why}", called(entry))));
        if let Some((name, short)) = names.get(entry.name).zip(entry.short) {
            if joaat(name) != short {
                found.push(format!("{name}: its short hash is {short:08x}, not {:08x}", joaat(name)));
            }
        }
    }
    found
}

/// What reads a file's contents to the end and says why it could not.
pub type Reader<'a> = &'a (dyn Fn(&Entry, &[u8]) -> Option<String> + Sync);

/// The mistakes in an archive, and what is worth knowing but not a mistake. With `reader`, each file but
/// those that are archives is read too.
pub fn archive(exe: &Exe, names: &Names, archive: &Archive, reader: Option<Reader>) -> (Vec<String>, Vec<String>) {
    let (mut mistakes, mut notes) = (Vec::new(), Vec::new());
    match signed(exe, archive) {
        Ok(true) => {}
        Ok(false) if archive.header.by_nyxara() => notes.push("signature does not match: Nyxara wrote this archive, and the game takes it from the mod loader only".to_string()),
        Ok(false) => mistakes.push("signature does not match: the archive was changed".to_string()),
        Err(error) => mistakes.push(format!("signature: {error:#}")),
    }
    mistakes.extend(toc(names, archive));
    if let Some(reader) = reader {
        let read = |entry: &Entry| {
            let why = match archive.read(exe, entry) {
                Ok(contents) if contents.len() as u64 != entry.size => Some(format!("{} bytes instead of {}", contents.len(), entry.size)),
                Ok(contents) => reader(entry, &contents),
                Err(error) => Some(format!("{error:#}")),
            };
            why.map(|why| format!("{:016x}: {why}", entry.name))
        };
        let files = archive.entries.par_iter().filter(|entry| entry.kind != Some(0) && !archive.is_archive(entry));
        mistakes.extend(files.filter_map(read).collect::<Vec<_>>());
    }
    (mistakes, notes)
}

#[cfg(test)]
mod tests {
    use nyxara_core::verify::*;

    #[test]
    fn a_signature_belongs_to_its_message() {
        // with 1 as the exponent, a signature is what was signed
        let key = Rsa { modulus: vec![0xF1; 64], exponent: vec![1] };
        let sum = Sha256::digest(b"message");
        let signature = [&[0, 1][..], &[0xFF; 10], &[0], &SHA_256, &sum].concat();
        assert!(signs(&key, &signature, &sum));
        assert!(!signs(&key, &signature, &Sha256::digest(b"another")));
        assert!(!signs(&key, &signature[1..63], &sum) && !signs(&Rsa { modulus: vec![3], exponent: vec![1] }, &signature, &sum));
    }

    #[test]
    fn resources_that_the_game_cannot_load() {
        let entry = |virt: u64, second: u64, sizes: &[u32]| {
            let chunks: Vec<Chunk> = sizes.iter().map(|&size| Chunk { stored: size, zeros: 0, unpacked: size, method: Chunk::AS_IS }).collect();
            let stored = 16 + chunks.iter().map(|chunk| chunk.room() as u64).sum::<u64>();
            Entry { name: 1, short: None, kind: Some(5), at: 0, stored, size: virt + second, cipher: None, chunks, chunk_form: 2, deflate: false, digest: None, first: virt }
        };
        for (virt, second, sizes) in [(0x2_0010, 0x40, &[0x2_0000, 0x10, 0x40][..]), (0x2_0000, 0, &[0x1_0000, 0x1_0000]), (0x20, 0x1_0000, &[0x20, 0x1_0000])] {
            assert_eq!(placement(&entry(virt, second, sizes)), None);
        }
        for (virt, second, sizes) in [(0x2_0010, 0, &[0x2_0010][..]), (0x30, 0, &[0x20]), (0x20, 0, &[0x20, 0x10]), (0x20, 0x20, &[0x40])] {
            assert!(placement(&entry(virt, second, sizes)).is_some(), "{sizes:x?}");
        }
        let mut late = entry(0x20, 0, &[0x20]);
        late.stored -= 16;
        assert!(placement(&late).is_some());
    }
}
