//! Reading resources: files that the game loads as they are, so that their parts point at each other by address.
//! The first block of such a file is loaded to one place, what follows it to another.

use nyxara_core::error::{bail, Context, Result};

/// Where the game's tools put the two blocks. The addresses in a file count from there.
const FIRST_BLOCK: u64 = 0x5000_0000;
const SECOND_BLOCK: u64 = 0x6000_0000;
const BLOCK_ROOM: u64 = 0x1000_0000;

/// Something with a fixed number of bytes in a file, the lowest byte first.
pub trait Value: Sized {
    const SIZE: usize;
    /// `bytes` are `SIZE` ones.
    fn read(bytes: &[u8]) -> Self;
}

macro_rules! numbers {
    ($($number:ty)*) => {$(
        impl Value for $number {
            const SIZE: usize = size_of::<$number>();
            fn read(bytes: &[u8]) -> Self {
                <$number>::from_le_bytes(std::array::from_fn(|at| bytes[at]))
            }
        }
    )*};
}
numbers!(u8 i8 u16 i16 u32 i32 u64 i64 f32 f64);

impl<T: Value, const N: usize> Value for [T; N] {
    const SIZE: usize = N * T::SIZE;
    fn read(bytes: &[u8]) -> Self {
        std::array::from_fn(|at| T::read(&bytes[at * T::SIZE..][..T::SIZE]))
    }
}

/// The value at `at`, if the file goes that far.
pub fn value<T: Value>(bytes: &[u8], at: usize) -> Option<T> {
    bytes.get(at..at.checked_add(T::SIZE)?).map(T::read)
}

/// The values that `bytes` consist of.
pub fn values<T: Value>(bytes: &[u8]) -> impl ExactSizeIterator<Item = T> + use<'_, T> {
    bytes.chunks_exact(T::SIZE).map(T::read)
}

/// A number of 16 bits: a sign, 5 bits for the power of two, 10 bits of digits.
pub fn half(bits: u16) -> f32 {
    let (power, digits) = ((bits >> 10 & 31) as i32, (bits & 1023) as f32);
    let size = match power {
        0 => digits * 2f32.powi(-24),
        31 if digits == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1024.0 + digits) * 2f32.powi(power - 25),
    };
    if bits >> 15 == 1 { -size } else { size }
}

/// The nearest number of 16 bits, the even one of two that are as near.
pub fn to_half(number: f32) -> u16 {
    let sign = (number.is_sign_negative() as u16) << 15;
    let size = number.abs();
    if size.is_nan() {
        return sign | 0x7E00;
    }
    // below the 31 steps that the power has, all digits count from the lowest one
    let power = (size.to_bits() >> 23) as i32 - 127;
    let power = power.max(-14);
    if power > 15 {
        return sign | 0x7C00;
    }
    let digits = (size * 2f32.powi(10 - power)).round_ties_even() as u16;
    // 1024 of the digits are the first step of the power itself, and digits that round up carry into it
    sign | (((power + 14) as u16) << 10) + digits
}

/// Goes through a file from the front to the back.
pub struct Cursor<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
}

impl<'a> Cursor<'a> {
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let rest = self.bytes.get(self.at..).unwrap_or(&[]);
        let part = rest.get(..count).with_context(|| format!("the file ends at {}, and needs {count} bytes from {} on", self.bytes.len(), self.at))?;
        self.at += count;
        Ok(part)
    }

    pub fn get<T: Value>(&mut self) -> Result<T> {
        self.take(T::SIZE).map(T::read)
    }

    /// `count` values, one after another.
    pub fn list<T: Value>(&mut self, count: usize) -> Result<Vec<T>> {
        Ok(values(self.take(count.saturating_mul(T::SIZE))?).collect())
    }
}

#[derive(Clone, Copy)]
pub struct Resource<'a> {
    pub bytes: &'a [u8],
    /// The length of the first block.
    pub first: usize,
}

impl<'a> Resource<'a> {
    pub fn new(bytes: &'a [u8], first: usize) -> Resource<'a> {
        Resource { bytes, first }
    }

    pub fn part(&self, at: usize, length: usize) -> Result<&'a [u8]> {
        at.checked_add(length).and_then(|end| self.bytes.get(at..end)).with_context(|| format!("the file ends before 0x{at:X} + {length}"))
    }

    pub fn get<T: Value>(&self, at: usize) -> Result<T> {
        self.part(at, T::SIZE).map(T::read)
    }

    /// `count` values, one after another.
    pub fn list<T: Value>(&self, at: usize, count: usize) -> Result<Vec<T>> {
        Ok(values(self.part(at, count.checked_mul(T::SIZE).context("a list too long for any file")?)?).collect())
    }

    /// Where in the file `address` is; None if it is 0, which stands for nothing.
    pub fn locate(&self, address: u64) -> Result<Option<usize>> {
        let place = match address {
            0 => return Ok(None),
            FIRST_BLOCK..SECOND_BLOCK => (address - FIRST_BLOCK) as usize,
            _ if (SECOND_BLOCK..SECOND_BLOCK + BLOCK_ROOM).contains(&address) => (address - SECOND_BLOCK) as usize + self.first,
            _ => bail!("0x{address:X} is not an address in a file"),
        };
        if place >= self.bytes.len() {
            bail!("the address 0x{address:X} is behind the end of the file");
        }
        Ok(Some(place))
    }

    /// Where the address at `at` leads if that is in the first block, where the structure of a file is. For looking at what
    /// may be no address at all.
    pub fn near(&self, at: usize) -> Option<usize> {
        let place = value::<u64>(self.bytes, at)?.checked_sub(FIRST_BLOCK)?;
        (place < self.first as u64).then_some(place as usize)
    }

    /// The same for the second block, where the bulk of the data is.
    pub fn far(&self, at: usize) -> Option<usize> {
        let place = value::<u64>(self.bytes, at)?.checked_sub(SECOND_BLOCK)?;
        (place < self.bytes.len().saturating_sub(self.first) as u64).then(|| self.first + place as usize)
    }

    /// Where in the file the address at `at` leads.
    pub fn pointer(&self, at: usize) -> Result<Option<usize>> {
        self.locate(self.get(at)?).with_context(|| format!("at 0x{at:X}"))
    }

    /// The same, for an address that cannot be missing.
    pub fn target(&self, at: usize) -> Result<usize> {
        self.pointer(at)?.with_context(|| format!("there is no address at 0x{at:X}"))
    }

    /// `count` addresses, one after another.
    pub fn pointers(&self, at: usize, count: usize) -> Result<Vec<Option<usize>>> {
        self.list(at, count)?.into_iter().map(|address| self.locate(address)).collect()
    }
}

impl<'a> Resource<'a> {
    /// The name that the game's tools left in many resources, "picador.#ft", as name and type: ("picador", "ft"). An address
    /// leads to where it starts, for what stands right before it can look like a part of it.
    pub fn own_name(&self) -> Option<(&'a str, &'a str)> {
        let block = &self.bytes[..self.first.min(self.bytes.len())];
        let is_part = |byte: u8| byte.is_ascii_graphic() || byte == b' ';
        let addresses = || (0..block.len() / 8).filter_map(|number| self.near(number * 8));
        for mark in block.windows(5).enumerate().filter(|(_, part)| part.starts_with(b".#") && part[2..4].iter().all(u8::is_ascii_alphanumeric) && part[4] == 0).map(|(at, _)| at) {
            let start = block[..mark].iter().rposition(|&byte| !is_part(byte)).map_or(0, |at| at + 1);
            let start = addresses().filter(|place| (start..mark).contains(place)).min().unwrap_or(start);
            let text = |part: &'a [u8]| std::str::from_utf8(part).ok().filter(|text| !text.is_empty());
            if let (Some(name), Some(kind)) = (text(&block[start..mark]), text(&block[mark + 2..mark + 4])) {
                return Some((name, kind));
            }
        }
        None
    }
}

/// Where the first block ends, for a resource whose table of contents is lost: at one of `ends`, the places where a chunk ends.
/// It is the first one that all addresses in the block before it agree with. None: no address says anything.
pub fn first_block(bytes: &[u8], ends: impl IntoIterator<Item = usize>) -> Option<usize> {
    let (mut seen, mut near, mut far) = (0, 0u64, 0u64);     // how far the addresses before `seen` reach into each block
    for end in ends.into_iter().filter(|&end| end <= bytes.len()) {
        for word in values::<u64>(&bytes[seen..end]) {
            match word {
                FIRST_BLOCK..SECOND_BLOCK => near = near.max(word - FIRST_BLOCK + 1),
                _ if (SECOND_BLOCK..SECOND_BLOCK + BLOCK_ROOM).contains(&word) => far = far.max(word - SECOND_BLOCK + 1),
                _ => {}
            }
        }
        seen = end - end % 8;
        if near > 0 && near <= end as u64 && far <= (bytes.len() - end) as u64 {
            return Some(end);
        }
    }
    None
}

/// Makes files for tests: a block of zeros to write values and addresses into.
#[cfg(any(test, feature = "testing"))]
pub mod making {
    use nyxara_core::resource::FIRST_BLOCK;

    pub trait Put {
        fn put(&mut self, at: usize, bytes: impl AsRef<[u8]>);
        fn put_address(&mut self, at: usize, to: usize);
    }

    impl Put for Vec<u8> {
        fn put(&mut self, at: usize, bytes: impl AsRef<[u8]>) {
            let bytes = bytes.as_ref();
            self[at..at + bytes.len()].copy_from_slice(bytes);
        }
        fn put_address(&mut self, at: usize, to: usize) {
            self.put(at, (FIRST_BLOCK + to as u64).to_le_bytes());
        }
    }

    pub fn floats(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    pub fn shorts(numbers: &[i16]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::*;
    use nyxara_core::resource::making::Put;

    #[test]
    fn halves() {
        for bits in 0..=u16::MAX {
            let number = half(bits);
            assert!(number.is_nan() || to_half(number) == bits, "{bits:04x} is {number}");
        }
        assert_eq!([0x3C00, 0xC000, 0x0001, 0x7BFF].map(half), [1.0, -2.0, 5.9604645e-8, 65504.0]);
        // halfway between two: the even one, also where the digits carry over
        assert_eq!([1.0 + 1.0 / 2048.0, 1.0 + 3.0 / 2048.0, 2.0 - 1.0 / 4096.0, 1e-9, 65535.0].map(to_half), [0x3C00, 0x3C02, 0x4000, 0, 0x7C00]);
    }

    #[test]
    fn values_and_addresses() {
        let mut file = vec![0; 0x28];
        file.put_address(0, 0x10);
        file.put(8, 0x6000_0004u64.to_le_bytes());
        file.put(0x10, 0x7000_0000u64.to_le_bytes());
        file.put(0x18, 1.5f32.to_le_bytes());
        let resource = Resource::new(&file, 0x20);
        assert_eq!((resource.pointer(0).unwrap(), resource.target(8).unwrap(), resource.pointer(0x20).unwrap()), (Some(0x10), 0x24, None));
        assert!(resource.pointer(0x10).is_err() && resource.target(0x20).is_err() && resource.pointer(0x24).is_err());
        assert_eq!([0, 8, 0x10, 0x20, 0x24].map(|at| (resource.near(at), resource.far(at))), [(Some(0x10), None), (None, Some(0x24)), (None, None), (None, None), (None, None)]);
        assert_eq!(resource.get::<[f32; 2]>(0x18).unwrap(), [1.5, 0.0]);
        assert_eq!(resource.list::<u16>(0, 3).unwrap(), [0x10, 0x5000, 0]);
        assert!(resource.list::<u64>(0, usize::MAX / 4).is_err() && value::<u32>(&file, usize::MAX).is_none());
        file.truncate(0x22);
        assert!(Resource::new(&file, 0x20).pointer(8).is_err());
    }

    /// The last byte of each block has an address, the one behind it has none, and a file without a second block has no place there.
    #[test]
    fn addresses_at_the_edges() {
        let file = vec![0; 0x30];
        let resource = Resource::new(&file, 0x20);
        assert_eq!([0x5000_0000, 0x5000_001F, 0x6000_0000, 0x6000_000F].map(|address| resource.locate(address).unwrap()), [Some(0), Some(0x1F), Some(0x20), Some(0x2F)]);
        assert!([0x4FFF_FFFF, 0x6000_0010, 0x7000_0000, u64::MAX].iter().all(|&address| resource.locate(address).is_err()));
        assert!(Resource::new(&file, 0x30).locate(0x6000_0000).is_err() && Resource::new(&[], 0).locate(0x5000_0000).is_err());
        assert!(Resource::new(&file, usize::MAX).near(0x28).is_none() && resource.part(usize::MAX, 2).is_err() && resource.part(0x30, 0).unwrap().is_empty());
        let mut reader = Cursor { bytes: &file, at: 0x2C };
        assert!(reader.get::<u64>().is_err() && reader.at == 0x2C && reader.get::<u32>().is_ok() && reader.take(1).is_err() && reader.take(0).is_ok());
        assert!(Cursor { bytes: &file, at: usize::MAX }.take(1).is_err());
    }

    #[test]
    fn a_resource_says_what_it_is_called() {
        let mut file = vec![0; 0x60];
        file.put(0x20, b"xyzpicador.#ft\0");
        assert_eq!(Resource::new(&file, 0x60).own_name(), Some(("xyzpicador", "ft")));
        file.put_address(8, 0x23);
        assert_eq!(Resource::new(&file, 0x60).own_name(), Some(("picador", "ft")));
        // in the second block, cut short, or without a name
        assert_eq!((Resource::new(&file, 0x20).own_name(), Resource::new(&file[..0x2E], 0x2E).own_name()), (None, None));
        file.put(0x20, b"\0\0\0\0\0\0\0\0\0\0.#ft\0");
        assert_eq!(Resource::new(&file, usize::MAX).own_name(), None);
    }

    #[test]
    fn the_first_block_ends_where_its_addresses_do() {
        let mut file = vec![0; 0x100];
        assert_eq!(first_block(&file, [0x40, 0x100]), None);
        file.put_address(0, 0x50);
        file.put(0x58, 0x6000_0070u64.to_le_bytes());
        assert_eq!(first_block(&file, [0x40, 0x80, 0xC0, 0x100]), Some(0x80));
        assert_eq!((first_block(&file, [0x40]), first_block(&file, [0x100]), first_block(&file, [0x200])), (None, None, None));
    }
}
