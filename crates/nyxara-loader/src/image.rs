//! What the loader needs to know about a program: where it starts, where it keeps the addresses of the functions that it
//! uses, which parts of it are code and whether it is the game. It is read from its file or from memory.

use nyxara_mods::memory;
use std::cell::RefCell;
use std::fs::File;
use std::ops::Range;
use std::os::windows::fs::FileExt;

enum Source {
    File(File),
    Memory(usize),
}

struct Section {
    place: Range<u64>,
    /// Where it is in the file, and how much of it is there. The rest is 0.
    from: u64,
    stored: u64,
    code: bool,
}

pub struct Image {
    source: Source,
    /// Where the program starts, 0 if it does not say.
    pub start: u32,
    sections: Vec<Section>,
    imports: u32,
    debug: (u32, u32),
    /// The piece that was read last, and where it begins. Most of what is needed next is in it.
    piece: RefCell<(u64, Vec<u8>)>,
}

const PIECE: usize = 1 << 16;

impl Image {
    pub fn in_file(file: File) -> Option<Self> {
        Self::open(Source::File(file))
    }

    pub fn in_memory(base: usize) -> Option<Self> {
        Self::open(Source::Memory(base))
    }

    fn open(source: Source) -> Option<Self> {
        const LARGEST_HEADERS: u32 = 1 << 20;
        let mut image = Self { source, start: 0, sections: Vec::new(), imports: 0, debug: (0, 0), piece: Default::default() };
        // the headers are the same in the file and in memory
        image.sections.push(Section { place: 0..LARGEST_HEADERS.into(), from: 0, stored: LARGEST_HEADERS.into(), code: false });
        if image.bytes(0, 2)? != b"MZ" {
            return None;
        }
        let header = image.number(0x3C)?;
        if image.bytes(header, 4)? != b"PE\0\0" {
            return None;
        }
        let half = |place: u32| Some(u16::from_le_bytes(image.bytes(place, 2)?.try_into().ok()?));
        let (sections, optional) = (half(header.checked_add(6)?)?, header.checked_add(24)?);
        const FOR_64_BITS: u16 = 0x20B;
        if half(optional)? != FOR_64_BITS {
            return None;
        }
        let first = optional.checked_add(half(header + 20)?.into())?;
        let mut found = Vec::new();
        for place in (0..u32::from(sections)).map(|index| first.checked_add(40 * index)) {
            const CODE: u32 = 0x2000_0000;
            let field = |offset| image.number(place?.checked_add(offset)?).map(u64::from);
            let (size, start, stored, from) = (field(8)?, field(12)?, field(16)?, field(20)?);
            let stored = stored.min(size.max(1).next_multiple_of(0x1000));
            found.push(Section { place: start..start + size.max(stored), from, stored, code: field(36)? as u32 & CODE != 0 });
        }
        (image.start, image.imports) = (image.number(optional + 16)?, image.number(optional + 120)?);
        image.debug = (image.number(optional + 160)?, image.number(optional + 164)?);
        let headers = u64::from(image.number(optional + 60)?).min(LARGEST_HEADERS.into());
        (image.sections[0].place.end, image.sections[0].stored) = (headers, headers);
        image.sections.append(&mut found);
        Some(image)
    }

    /// Reads as much of `into` as there is at `from`.
    fn read(&self, from: u64, into: &mut [u8]) -> usize {
        match &self.source {
            Source::File(file) => {
                let mut done = 0;
                while let Ok(length @ 1..) = file.seek_read(&mut into[done..], from + done as u64) {
                    done += length;
                }
                done
            }
            Source::Memory(base) => {
                // memory comes in pages, and the next one may not be there
                const PAGE: usize = 0x1000;
                let Some(from) = usize::try_from(from).ok().and_then(|from| base.checked_add(from)) else { return 0 };
                if memory::read(from, into) {
                    return into.len();
                }
                let mut done = 0;
                while done < into.len() {
                    let length = (PAGE - (from + done) % PAGE).min(into.len() - done);
                    if !memory::read(from + done, &mut into[done..done + length]) {
                        break;
                    }
                    done += length;
                }
                done
            }
        }
    }

    /// `length` bytes of the program as it is in memory. None if they are not in it, or not in one part of it.
    fn bytes(&self, place: u32, length: usize) -> Option<Vec<u8>> {
        let (place, end) = (u64::from(place), u64::from(place) + length as u64);
        let section = self.sections.iter().find(|section| section.place.start <= place && end <= section.place.end)?;
        let from = match self.source {
            Source::Memory(_) => place,
            Source::File(_) if end - section.place.start > section.stored => return None,
            Source::File(_) => section.from + (place - section.place.start),
        };
        let mut piece = self.piece.borrow_mut();
        let inside = |piece: &(u64, Vec<u8>)| {
            let at = usize::try_from(from.checked_sub(piece.0)?).ok()?;
            Some(piece.1.get(at..at.checked_add(length)?)?.to_vec())
        };
        if let Some(bytes) = inside(&piece) {
            return Some(bytes);
        }
        let mut bytes = vec![0; length.max(PIECE)];
        let read = self.read(from, &mut bytes);
        bytes.truncate(read);
        *piece = (from, bytes);
        inside(&piece)
    }

    fn number(&self, place: u32) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(place, 4)?.try_into().ok()?))
    }

    /// The text at `place`, up to the 0 at its end.
    fn text(&self, place: u32) -> Option<String> {
        const LONGEST: u32 = 1024;
        let mut text = Vec::new();
        for place in (0..LONGEST).map(|offset| place.checked_add(offset)) {
            match self.bytes(place?, 1)?[0] {
                0 => return Some(String::from_utf8_lossy(&text).into_owned()),
                letter => text.push(letter),
            }
        }
        None
    }

    /// Where the program keeps the addresses of these functions of other libraries.
    pub fn imports<const N: usize>(&self, names: [&str; N]) -> [Option<u32>; N] {
        let mut slots = [None; N];
        for library in (0..).map_while(|index| self.imported(index)) {
            // all of them first, then their names: the two lie in different places
            for (name, slot) in library {
                let Some(name) = self.text(name) else { continue };
                if let Some(index) = names.iter().position(|&wanted| wanted == name) {
                    slots[index] = slots[index].or(Some(slot));
                }
            }
            if slots.iter().all(Option::is_some) {
                break;
            }
        }
        slots
    }

    /// The functions that the program uses from its library number `index`: where the name of each is, and its address.
    /// None after the last library.
    fn imported(&self, index: u32) -> Option<Vec<(u32, u32)>> {
        const BY_NUMBER: u32 = 1 << 31;
        let entry = self.imports.checked_add(index.checked_mul(20)?).filter(|_| self.imports != 0)?;
        let (names, library, slots) = (self.number(entry)?, self.number(entry.checked_add(12)?)?, self.number(entry.checked_add(16)?)?);
        if library == 0 {
            return None;
        }
        let names = if names == 0 { slots } else { names };
        let mut functions = Vec::new();
        for offset in (0..u32::MAX).step_by(8) {
            let Some(entry) = names.checked_add(offset).and_then(|place| self.bytes(place, 8)) else { break };
            let (name, flags) = (u32::from_le_bytes(entry[..4].try_into().unwrap()), u32::from_le_bytes(entry[4..].try_into().unwrap()));
            if (name, flags) == (0, 0) {
                break;
            }
            if let (0, Some(name), Some(slot)) = (flags & BY_NUMBER, name.checked_add(2), slots.checked_add(offset)) {
                functions.push((name, slot));
            }
        }
        Some(functions)
    }

    /// Whether this is the game. The program carries the name of the file that its makers look for mistakes with.
    pub fn is_game(&self) -> bool {
        const BY_FILE: u32 = 2;
        (0..self.debug.1 / 28).map_while(|index| self.debug.0.checked_add(28 * index)).any(|entry| {
            let name = || {
                let (kind, place) = (self.number(entry.checked_add(12)?)?, self.number(entry.checked_add(20)?)?);
                if self.debug.0 == 0 || kind != BY_FILE || self.bytes(place, 4)? != b"RSDS" {
                    return None;
                }
                Some(self.text(place.checked_add(24)?)?.to_ascii_lowercase())
            };
            name().is_some_and(|name| {
                let file = name.rsplit(['\\', '/']).next().unwrap_or("");
                file.strip_prefix("game_").and_then(|rest| rest.strip_suffix("_master.pdb")).is_some_and(|platform| !platform.is_empty())
            })
        })
    }

    /// Every place in the code where `wanted` is. None in it stands for any byte.
    pub fn find_code(&self, wanted: &[Option<u8>]) -> Vec<u32> {
        const STEP: usize = 1 << 20;
        let (first, mut found) = (wanted.first().copied().flatten(), Vec::new());
        for section in self.sections.iter().filter(|section| section.code) {
            for start in section.place.clone().step_by(STEP) {
                // a little of the next part too, for what lies across the two
                let length = (section.place.end - start).min((STEP + wanted.len() - 1) as u64) as usize;
                let mut bytes = vec![0; length];
                let from = if let Source::File(_) = self.source { section.from + start - section.place.start } else { start };
                let read = self.read(from, &mut bytes);
                let hits = bytes[..read].windows(wanted.len()).enumerate().filter(|(_, bytes)| {
                    first.is_none_or(|first| first == bytes[0]) && bytes.iter().zip(wanted).all(|(byte, wanted)| wanted.is_none_or(|wanted| wanted == *byte))
                });
                found.extend(hits.map(|(offset, _)| start as u32 + offset as u32));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use nyxara_mods::image::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

    fn own() -> [Image; 2] {
        let file = File::open(std::env::current_exe().unwrap()).unwrap();
        [Image::in_file(file).unwrap(), Image::in_memory(unsafe { GetModuleHandleW(std::ptr::null()) } as usize).unwrap()]
    }

    #[test]
    fn the_file_and_the_memory_say_the_same() {
        let [file, memory] = own();
        assert!(file.start != 0 && file.start == memory.start);
        let names = ["HeapAlloc", "GetProcAddress", "NoSuchFunction"];
        let slots = file.imports(names);
        assert!(slots[0].is_some() && slots[1].is_some() && slots[2].is_none());
        assert_eq!(slots, memory.imports(names));
        assert!(!file.is_game() && !memory.is_game());
    }

    #[test]
    fn the_address_of_a_function_is_in_its_slot() {
        let [_, memory] = own();
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let slot = memory.imports(["GetLastError"])[0].unwrap();
        let mut begin = [0];
        assert!(memory::read(memory::pointer(base + slot as usize).unwrap(), &mut begin));
    }

    #[test]
    fn finds_code() {
        #[inline(never)]
        extern "system" fn odd() -> u64 {
            std::hint::black_box(0x1357_9BDF_0246_8ACE)
        }
        assert_eq!(odd(), 0x1357_9BDF_0246_8ACE);
        let mut wanted: Vec<_> = 0x1357_9BDF_0246_8ACE_u64.to_le_bytes().map(Some).into();
        wanted[3] = None;
        let [file, memory] = own();
        let places = file.find_code(&wanted);
        assert!(!places.is_empty());
        assert_eq!(places, memory.find_code(&wanted));
        assert!(memory.find_code(&[Some(1); 64]).is_empty());
    }

    #[test]
    fn what_is_no_program_is_refused() {
        let zeros = [0_u64; 16];
        assert!(Image::in_memory(0).is_none() && Image::in_memory(&raw const zeros as usize).is_none());
        let path = std::env::temp_dir().join(format!("nyxara-loader-image-{}", std::process::id()));
        let whole = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let mut far = whole[..4096].to_vec();
        far[0x3C..0x40].copy_from_slice(&0xFFFF_FFF0_u32.to_le_bytes());
        for bytes in [&b""[..], b"MZ", &whole[..0x40], &whole[..0x150], &far] {
            std::fs::write(&path, bytes).unwrap();
            assert!(Image::in_file(File::open(&path).unwrap()).is_none(), "{} bytes", bytes.len());
        }
        // cut off behind the headers: it can be opened, but nothing is found in it
        std::fs::write(&path, &whole[..0x600]).unwrap();
        let cut = Image::in_file(File::open(&path).unwrap()).unwrap();
        assert_eq!(cut.imports(["HeapAlloc"]), [None]);
        assert!(!cut.is_game() && cut.find_code(&[Some(0xC3)]).len() < 0x600);
        drop(cut);
        std::fs::remove_file(&path).unwrap();
    }
}
