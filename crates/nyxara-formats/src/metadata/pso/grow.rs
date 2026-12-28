//! Making lists longer. Nothing says how much room a list has in its block, so the block gets a longer copy of the list
//! at its end, and the list's link is led there. Links count from the start of a block: none of the others changes.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::value;
use nyxara_formats::metadata::pso::tree::Array;
use nyxara_formats::metadata::pso::{Form, Layout};

/// The contents of a file that is being changed.
#[derive(Clone)]
pub struct File {
    pub bytes: Vec<u8>,
    /// The length of a resource's first block.
    pub first: usize,
}

/// How many parts the game takes to load a first block of this length: one for its whole 64 KiB, one for the rest.
fn parts(length: usize) -> usize {
    (length & 0x7FFF_0000 != 0) as usize + (length & 0xFFF0 != 0) as usize
}

impl File {
    pub fn layout(&self) -> Result<Layout<'_>> {
        Layout::any(&self.bytes, self.first)
    }

    /// Adds `more` copies of its last item to a list. If the items are links, what the last one leads to is copied, too.
    pub fn lengthen(&mut self, array: &Array, more: usize) -> Result<()> {
        let layout = self.layout()?;
        let (link_at, count_at, width) = Array::head(array.kind).context("a list of fixed length cannot get items")?;
        ensure!(array.count > 0, "a list without items has none to copy");
        ensure!(array.at + (link_at + 8).max(count_at + 2 * width) <= self.bytes.len(), "the file ends in the middle of a list's place");
        // the list's place moves when its own block does, but not within the block
        let (head_block, head_at) = layout.block_at(array.at)?;
        let target = layout.follow(array.link)?.context("a list without items")?;
        let mut items = self.bytes[target.at..target.at + array.count * array.width].to_vec();
        let last = items[items.len() - array.width..].to_vec();
        let record = if array.links { layout.follow(layout.number(target.at + items.len() - array.width, 8)?)? } else { None };
        match record {
            None => items.extend(last.repeat(more)),
            Some(record) => {
                let size = layout.size(record.class).context("a link to a record of a class that the schema does not have")?;
                let copies = self.bytes[record.at..record.at + size].repeat(more);
                let start = self.append(record.block, &copies)?;
                for number in 0..more {
                    items.extend(led(value(&last, 0).unwrap(), start + number * size).to_le_bytes());
                }
            }
        }
        let count = items.len() / array.width;
        ensure!(width == 4 || count <= u16::MAX as usize, "a list of this kind can have 65,535 items at most");
        let start = self.append(target.block, &items)?;

        let at = self.layout()?.blocks[head_block].at + head_at;
        self.bytes[at + link_at..][..8].copy_from_slice(&led(array.link, start).to_le_bytes());
        for at in [at + count_at, at + count_at + width] {
            self.bytes[at..][..width].copy_from_slice(&count.to_le_bytes()[..width]);
        }
        Ok(())
    }

    /// Adds bytes to a block and says where in the block they start.
    fn append(&mut self, block: usize, more: &[u8]) -> Result<usize> {
        let layout = self.layout()?;
        let (form, table, number, block) = (layout.form, layout.table, block, layout.blocks[block]);
        let mut longer = self.bytes[block.at..block.at + block.length].to_vec();
        longer.resize(block.length.next_multiple_of(16), 0);
        let start = longer.len();
        longer.extend_from_slice(more);
        let row = table + 16 * number;
        match form {
            Form::Older => bail!("a list of the older form cannot get items"),
            Form::File => {
                // it grows where it is, and all that follows moves on
                longer.resize(longer.len().next_multiple_of(16), 0);
                let length = u32::try_from(longer.len()).context("a block of more than 4 GiB")?;
                let section = u32::from_be_bytes(value(&self.bytes, 4).unwrap()) as usize;
                let end = (block.at + block.length).next_multiple_of(16).min(section);
                let section = section + block.at + longer.len() - end;
                self.bytes.splice(block.at..end, longer);
                self.bytes[row + 4..row + 8].copy_from_slice(&length.to_le_bytes());
                self.bytes[4..8].copy_from_slice(&(section as u32).to_be_bytes());
            }
            Form::Resource => {
                // a copy of it goes to the end of the first block, and its row leads there
                let length = longer.len() as u32;
                let mut first = self.first + longer.len().next_multiple_of(16);
                if parts(first) > parts(self.first) {
                    first = first.next_multiple_of(0x1_0000);
                }
                ensure!(first < 0x1000_0000, "the resource would get too long");
                let moved = first - self.first;
                longer.resize(moved, 0);
                self.bytes.splice(self.first..self.first, longer);
                let row = if row < self.first { row } else { row + moved };
                self.bytes[row + 4..row + 8].copy_from_slice(&length.to_le_bytes());
                self.bytes[row + 8..row + 16].copy_from_slice(&(0x5000_0000 + self.first as u64).to_le_bytes());
                // how much of the block is used: the game would give back what lies behind it
                self.bytes[0x4E..0x50].fill(0);
                self.first = first;
            }
        }
        Ok(start)
    }

    /// Takes the items with these numbers out of a list: the others close up, and the list says how many are left.
    pub fn shorten(&mut self, array: &Array, gone: &[usize]) -> Result<()> {
        let layout = self.layout()?;
        let (_, count_at, width) = Array::head(array.kind).context("a list of fixed length cannot lose items")?;
        let start = layout.follow(array.link)?.context("a list without items")?.at;
        let turned = layout.form == Form::Older;
        let place = |number: usize| start + number * array.width;
        let mut kept = 0;
        for number in (0..array.count).filter(|number| !gone.contains(number)) {
            self.bytes.copy_within(place(number)..place(number + 1), place(kept));
            kept += 1;
        }
        self.bytes[place(kept)..place(array.count)].fill(0);
        let number = &mut self.bytes[array.at + count_at..][..width];
        number.copy_from_slice(&kept.to_le_bytes()[..width]);
        if turned {
            number.reverse();
        }
        Ok(())
    }

    /// Writes the length and the checksum of a `PSIN` file into it, as the game compares them.
    pub fn seal(&mut self) {
        let Some(section) = nyxara_formats::metadata::pso::sections(&self.bytes).remove(b"CHKS").filter(|section| section.len() >= 16) else { return };
        let (length_at, sum_at) = (section.start + 8, section.start + 12);
        self.bytes[length_at..sum_at + 4].fill(0);
        let sum = checksum(&self.bytes);
        let length = self.bytes.len() as u32;
        self.bytes[length_at..sum_at].copy_from_slice(&length.to_be_bytes());
        self.bytes[sum_at..sum_at + 4].copy_from_slice(&sum.to_be_bytes());
    }
}

/// The link with another place in the same block.
fn led(link: u64, place: usize) -> u64 {
    const PLACE: u64 = 0xF_FFFF_FFFF << 20;
    link & !PLACE | (place as u64) << 20
}

/// Jenkins' hash one byte at a time, but bytes from 0x80 on count as numbers below 0, and it starts from a number.
fn checksum(bytes: &[u8]) -> u32 {
    let mut sum = 0x3FAC_7125u32;
    for byte in bytes {
        sum = sum.wrapping_add_signed((*byte as i8).into());
        sum = sum.wrapping_mul(1 + (1 << 10));
        sum ^= sum >> 6;
    }
    sum = sum.wrapping_mul(1 + (1 << 3));
    sum ^= sum >> 11;
    sum.wrapping_mul(1 + (1 << 15))
}

impl Layout<'_> {
    /// The block that `at` is in, and where in it.
    fn block_at(&self, at: usize) -> Result<(usize, usize)> {
        let found = self.blocks.iter().position(|block| (block.at..block.at + block.length).contains(&at));
        found.map(|block| (block, at - self.blocks[block].at)).context("a list that is in no block")
    }
}
