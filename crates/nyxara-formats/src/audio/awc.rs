//! Banks of sounds (`.awc`).
//!
//! A bank starts with `ADAT`, a word of flags, the number of its entries and the length of its head. Some flags add
//! more to the head (see `flag`). A word for each entry has the hash of its name (29 bits) and the number of its parts
//! (3 bits). Then every part has 8 bytes: where it is (28 bits), its length (28 bits) and its kind (8 bits, see `part`).
//!
//! An entry is a sound or music. A sound is samples of 16 bits, or Opus packets in pages of 2 KiB: the length of each
//! packet is before it, and a zero ends the page. Music has several channels that are heard together, in blocks. A
//! block has a head of 24 bytes for each channel (at +4 how many pages it has here, at +12 their units), then the first
//! unit of every page, then from the next 2 KiB on the pages of one channel after another. Units are samples times the
//! channels of the Opus stream, which can be two.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash::joaat;
use nyxara_core::resource::{value, Cursor};
use nyxara_formats::opus::{self, Opus};
use nyxara_formats::sound::{wav_file, Sound};
use std::borrow::Cow;
use std::collections::BTreeMap;

mod flag {
    /// The highest 8 and the lowest 16 bits are always these.
    pub const KNOWN: u32 = 0xFF00_FFFF;
    pub const ALWAYS: u32 = 0xFF00_0001;
    /// The number of the first part of each entry, with 16 bits.
    pub const FIRST_PARTS: u32 = 0x1_0000;
    /// A number, and one for each entry. What they mean is not known.
    pub const NUMBERS: u32 = 0x20_0000;
    /// Where the part of the file ends that the game keeps in memory.
    pub const LOADED: u32 = 0x40_0000;
}

mod part {
    /// The head of music: its number of blocks, the length of one, its number of channels, and 16 bytes for each: a
    /// hash, its units, and at +12 the codec.
    pub const MUSIC: u8 = 0x48;
    pub const DATA: u8 = 0x55;
    /// How loud a sound is, for every 4096 samples.
    pub const LOUDNESS: u8 = 0x36;
    /// The head of a sound: its samples, where it repeats from, at +8 the rate, at +12 the samples again, at +22 where
    /// it repeats from again, at +28 the codec.
    pub const SOUND: u8 = 0x76;
    /// The first sample of every page, or the first unit of every block of music.
    pub const STARTS: u8 = 0xA3;
}

pub const OPUS: u8 = 0x0B;
pub const PCM: u8 = 0x00;

const PAGE: usize = 0x800;
/// For how many samples there is one loudness.
const LOUDNESS_STEP: usize = 4096;
const HASH_BITS: u32 = 29;
/// Lengths and places have 28 bits.
const LARGEST: usize = 1 << 28;

pub enum Content {
    Opus(Opus),
    /// Samples of 16 bits, one channel.
    Pcm(Vec<u8>),
    /// Of another codec. These are few, and not understood yet.
    Unknown,
}

/// A sound, or a channel of music.
pub struct Stream {
    pub hash: u32,
    pub codec: u8,
    pub rate: u16,
    pub content: Content,
    /// The number of its entry in the bank.
    entry: usize,
    /// Which channel it is, if the entry is music.
    pub channel: Option<usize>,
    /// Another number that files of old versions of the converter are named after.
    older: Option<u32>,
}

impl Stream {
    /// Seconds and channels, if the sound is understood.
    pub fn length(&self) -> Option<(f64, usize)> {
        match &self.content {
            Content::Opus(opus) if !opus.packets.is_empty() => Some((opus.length() as f64 / f64::from(opus::RATE), opus.channels())),
            Content::Pcm(samples) if !samples.is_empty() => Some((samples.len() as f64 / 2.0 / f64::from(self.rate.max(1)), 1)),
            _ => None,
        }
    }

    /// The sound as a file in the form that loses nothing, and the file's ending. None if there is nothing to hear.
    pub fn file(&self) -> Result<Option<(&'static str, Vec<u8>)>> {
        self.length().map(|_| match &self.content {
            Content::Opus(opus) => Ok(("opus", opus.file(self.hash)?)),
            _ => Ok(("wav", self.wav()?)),
        }).transpose()
    }

    /// The sound as a WAV file.
    pub fn wav(&self) -> Result<Vec<u8>> {
        match &self.content {
            Content::Opus(opus) => Ok(opus.decode()?.wav()),
            Content::Pcm(samples) => Ok(wav_file(1, self.rate.into(), samples.clone())),
            Content::Unknown => bail!("this sound has the codec {:#04x}, which cannot be read yet", self.codec),
        }
    }

    /// The content of a sound file in the form that this stream has. Opus is taken as it is.
    pub fn fitting(&self, file: &[u8]) -> Result<Content> {
        match &self.content {
            Content::Opus(old) if file.windows(8).take(64).any(|part| part == b"OpusHead") => {
                let new = Opus::read(file)?;
                ensure!(new.channels() == old.channels(), "the file has {} channels, but the game's sound {}", new.channels(), old.channels());
                Ok(Content::Opus(new))
            }
            Content::Opus(old) => Opus::encode(&Sound::read(file)?.fit(old.channels(), opus::RATE)).map(Content::Opus),
            Content::Pcm(_) => {
                let samples = Sound::read(file)?.fit(1, self.rate.into()).whole();
                ensure!(!samples.is_empty(), "there is no sound in this file");
                Ok(Content::Pcm(samples.into_iter().flat_map(i16::to_le_bytes).collect()))
            }
            Content::Unknown => bail!("the game's sound has the codec {:#04x}, which cannot be written yet", self.codec),
        }
    }

    /// Whether a file that is named after this hash is for this stream.
    pub fn is_named(&self, hash: u32) -> bool {
        self.hash == hash || self.older == Some(hash)
    }
}

/// The hashes of all entries of a bank, whatever is in them.
pub fn hashes(contents: &[u8]) -> Result<Vec<u32>> {
    Ok(Bank::read(contents)?.entries.iter().map(|entry| entry.hash).collect())
}

/// The hash of an entry with this name, which can also be the hash itself in eight digits.
pub fn name_hash(name: &str) -> u32 {
    let digits = Some(name).filter(|name| name.len() == 8).and_then(|name| u32::from_str_radix(name, 16).ok());
    digits.unwrap_or_else(|| joaat(name)) & ((1 << HASH_BITS) - 1)
}

#[derive(Clone)]
struct Part<'a> {
    kind: u8,
    /// Where it is in the file that was read, and its length there. A new one has no place.
    old: Option<(usize, usize)>,
    bytes: Cow<'a, [u8]>,
}

#[derive(Clone)]
struct Entry<'a> {
    hash: u32,
    parts: Vec<Part<'a>>,
}

impl<'a> Entry<'a> {
    fn find(&self, kind: u8) -> Option<&Part<'a>> {
        self.parts.iter().find(|part| part.kind == kind)
    }

    /// Changes a part, if the entry has one of this kind.
    fn set(&mut self, kind: u8, bytes: impl FnOnce() -> Result<Vec<u8>>) -> Result<()> {
        match self.parts.iter_mut().find(|part| part.kind == kind) {
            Some(part) => part.bytes = Cow::Owned(bytes()?),
            None => ensure!(kind != part::DATA, "it has no data"),
        }
        Ok(())
    }

    /// Writes numbers into a head.
    fn write(&mut self, kind: u8, numbers: &[(usize, &[u8])]) -> Result<()> {
        let Some(part) = self.parts.iter_mut().find(|part| part.kind == kind) else { return Ok(()) };
        for (at, number) in numbers {
            part.bytes.to_mut().get_mut(*at..at + number.len()).context("the head of a sound is too short")?.copy_from_slice(number);
        }
        Ok(())
    }
}

pub struct Bank<'a> {
    flags: u32,
    /// Where what is kept in memory ends.
    loaded: Option<u32>,
    /// One more than there are entries.
    numbers: Vec<u32>,
    /// Sorted by their hashes.
    entries: Vec<Entry<'a>>,
    /// What the head has behind the list of parts.
    rest: &'a [u8],
    /// The length of the head.
    head: usize,
}

impl<'a> Bank<'a> {
    pub fn read(contents: &'a [u8]) -> Result<Bank<'a>> {
        let mut file = Cursor { bytes: contents, at: 0 };
        ensure!(file.take(4)? == b"ADAT", "this is no bank of sounds");
        let [flags, count, head] = file.get::<[u32; 3]>()?;
        ensure!(flags & flag::KNOWN == flag::ALWAYS, "a bank with the flags {flags:08x}, which are not known");
        let (count, head) = (count as usize, head as usize);
        let mut file = Cursor { bytes: contents.get(..head).context("the head of the bank is not all there")?, at: file.at };
        let has = |flag: u32| flags & flag != 0;
        let loaded = has(flag::LOADED).then(|| file.get()).transpose()?;
        if has(flag::FIRST_PARTS) {
            // they follow from the numbers of parts
            file.list::<u16>(count)?;
        }
        let numbers = if has(flag::NUMBERS) { file.list(count + 1)? } else { Vec::new() };
        let words = file.list::<u32>(count)?;
        let entries = words.into_iter().map(|word| {
            let parts = file.list::<u64>((word >> HASH_BITS) as usize)?.into_iter().map(|part| {
                let [at, length] = [part, part >> 28].map(|number| number as usize % LARGEST);
                let bytes = contents.get(at..at + length).with_context(|| format!("a part of an entry is at {at} with {length} bytes, but the file has only {}", contents.len()))?;
                Ok(Part { kind: (part >> 56) as u8, old: Some((at, length)), bytes: Cow::Borrowed(bytes) })
            }).collect::<Result<_>>()?;
            Ok(Entry { hash: word & ((1 << HASH_BITS) - 1), parts })
        }).collect::<Result<_>>()?;
        Ok(Bank { flags, loaded, numbers, entries, rest: &file.bytes[file.at..], head })
    }

    /// Everything there is to hear: the sounds, and the channels of the music.
    pub fn streams(&self) -> Result<Vec<Stream>> {
        let mut all = Vec::new();
        for (number, entry) in self.entries.iter().enumerate() {
            let Some(data) = entry.find(part::DATA).map(|part| &part.bytes[..]) else { continue };
            if let Some(head) = entry.find(part::MUSIC) {
                all.extend(music(&head.bytes, data, number)?);
                continue;
            }
            // one without a head is Opus
            let (codec, rate, samples) = match entry.find(part::SOUND).map(|part| &part.bytes[..]) {
                Some(head) => (|| Some((value(head, 28)?, value(head, 8)?, Some(value::<u32>(head, 0)?.into()))))().context("the head of a sound is too short")?,
                None => (OPUS, 0, None),
            };
            let content = match codec {
                OPUS => Content::Opus(Opus { packets: data.chunks(PAGE).flat_map(packets).collect(), samples }),
                PCM => Content::Pcm(data.to_vec()),
                _ => Content::Unknown,
            };
            all.push(Stream { hash: entry.hash, codec, rate, content, entry: number, channel: None, older: self.numbers.get(number).copied() });
        }
        Ok(all)
    }

    /// Puts other contents into streams, each given by its number. Says whether that changed anything.
    pub fn replace(&mut self, changes: Vec<(usize, Content)>) -> Result<bool> {
        let streams = self.streams()?;
        let (mut music, mut changed) = (BTreeMap::<usize, Vec<(usize, Opus)>>::new(), false);
        for (number, content) in changes {
            let stream = streams.get(number).with_context(|| format!("there is no sound {number}, only {}", streams.len()))?;
            match (&stream.content, content) {
                // a sound that does not say how long it is gets that from its packets, which makes it no other sound
                (Content::Opus(old), Content::Opus(new)) if old.packets == new.packets && old.length() == new.length() => {}
                (Content::Pcm(old), Content::Pcm(new)) if *old == new => {}
                (Content::Opus(_), Content::Opus(new)) => {
                    match stream.channel {
                        Some(channel) => music.entry(stream.entry).or_default().push((channel, new)),
                        None => self.entries[stream.entry].set_opus(new).with_context(|| format!("the sound {number}"))?,
                    }
                    changed = true;
                }
                (Content::Pcm(_), Content::Pcm(new)) => {
                    let entry = &mut self.entries[stream.entry];
                    entry.set_length(new.len() / 2)?;
                    entry.set(part::LOUDNESS, || Ok(loudness(new.chunks_exact(2).map(|sample| i16::from_le_bytes([sample[0], sample[1]])))))?;
                    entry.set(part::DATA, || Ok(new))?;
                    changed = true;
                }
                _ => bail!("the sound {number} has another codec"),
            }
        }
        // the channels of music are in blocks together, so all of them are written again
        for (entry, changes) in music {
            let mut channels: Vec<Opus> = streams.iter().filter(|stream| stream.entry == entry).filter_map(|stream| match &stream.content {
                Content::Opus(opus) => Some(opus.clone()),
                _ => None,
            }).collect();
            let entry = &mut self.entries[entry];
            for (channel, new) in changes {
                let units = u32::try_from(new.length() * new.channels() as u64).context("the music is too long")?;
                entry.write(part::MUSIC, &[(12 + 16 * channel + 4, &units.to_le_bytes())])?;
                channels[channel] = new;
            }
            entry.set_music(&channels)?;
        }
        Ok(changed)
    }

    /// Adds a sound with this hash, made from a file. In everything that the file does not tell it is like the first
    /// sound of the bank that is Opus, or else the first other one that can be written.
    pub fn add(&mut self, hash: u32, file: &[u8]) -> Result<()> {
        ensure!(hash != 0 && self.entries.iter().all(|entry| entry.hash != hash), "the bank already has a sound {hash:08x}");
        let streams = self.streams()?;
        let like = [OPUS, PCM].iter().find_map(|codec| streams.iter().find(|stream| stream.codec == *codec && stream.channel.is_none()));
        let like = like.context("the bank has no sound that the new one could be like")?;
        let content = like.fitting(file)?;
        let mut entry = Entry { hash, ..self.entries[like.entry].clone() };
        entry.parts.iter_mut().for_each(|part| part.old = None);
        let at = self.entries.partition_point(|entry| entry.hash < hash);
        self.entries.insert(at, entry);
        if !self.numbers.is_empty() {
            self.numbers.insert(at + 1, 0);
        }
        let new = self.streams()?.iter().position(|stream| stream.entry == at).context("the new sound cannot be read")?;
        self.replace(vec![(new, content)]).map(drop)
    }

    /// The bank as a file. The parts are in the same order as before, with as much room between them. What did not
    /// change stays the same if nothing before it did.
    pub fn write(&self) -> Result<Vec<u8>> {
        let count: usize = self.entries.iter().map(|entry| entry.parts.len()).sum();
        let mut out = [&b"ADAT"[..], &self.flags.to_le_bytes(), &(self.entries.len() as u32).to_le_bytes(), &[0; 4]].concat();
        out.extend(self.loaded.iter().flat_map(|end| end.to_le_bytes()));
        if self.flags & flag::FIRST_PARTS != 0 {
            ensure!(count <= usize::from(u16::MAX), "the bank would have too many parts: {count}");
            let mut first = 0;
            for entry in &self.entries {
                out.extend((first as u16).to_le_bytes());
                first += entry.parts.len();
            }
        }
        out.extend(self.numbers.iter().flat_map(|number| number.to_le_bytes()));
        out.extend(self.entries.iter().flat_map(|entry| (entry.hash | (entry.parts.len() as u32) << HASH_BITS).to_le_bytes()));
        let list = out.len();
        out.resize(list + 8 * count, 0);
        out.extend(self.rest);
        let head = out.len() as u32;
        out[12..16].copy_from_slice(&head.to_le_bytes());

        let mut parts: Vec<(usize, &Part)> = self.entries.iter().flat_map(|entry| &entry.parts).enumerate().collect();
        // those that had nothing in them have no place either
        let place = |part: &Part| part.old.filter(|old| old.1 > 0);
        parts.sort_by_key(|(_, part)| place(part).map_or(usize::MAX, |old| old.0));
        let mut old_end = self.head;
        for (number, part) in parts {
            let at = match place(part) {
                Some((at, length)) => {
                    let gap = at.checked_sub(old_end).context("parts of the bank share bytes, so it cannot be written again")?;
                    // usually the gap is there to get to a multiple of something
                    let step = [2, 4, 16, PAGE].into_iter().find(|step| old_end.next_multiple_of(*step) == at);
                    old_end = at + length;
                    step.map_or(out.len() + gap, |step| out.len().next_multiple_of(step))
                }
                // nothing before and nothing now
                None if part.bytes.is_empty() => part.old.map_or(0, |old| old.0),
                None => out.len().next_multiple_of(if part.kind == part::DATA { PAGE } else { 2 }),
            };
            let length = part.bytes.len();
            ensure!(at + length < LARGEST, "a bank can have at most 256 MiB");
            if place(part).is_some() || length > 0 {
                out.resize(at, 0);
                out.extend(&part.bytes[..]);
            }
            if self.loaded.is_some_and(|end| place(part).is_some_and(|(at, length)| at + length == end as usize)) {
                let end = (out.len() as u32).to_le_bytes();
                out[16..20].copy_from_slice(&end);
            }
            let word = u64::from(part.kind) << 56 | (length as u64) << 28 | at as u64;
            out[list + 8 * number..][..8].copy_from_slice(&word.to_le_bytes());
        }
        Ok(out)
    }
}

impl Entry<'_> {
    /// Writes the number of samples into the head of a sound.
    fn set_length(&mut self, samples: usize) -> Result<()> {
        let samples = u32::try_from(samples).context("the sound is too long")?;
        let repeats: Option<u32> = self.find(part::SOUND).and_then(|head| value(&head.bytes, 4));
        self.write(part::SOUND, &[(0, &samples.to_le_bytes()), (12, &samples.to_le_bytes())])?;
        if repeats.is_some_and(|from| from != u32::MAX && from >= samples) {
            // it cannot repeat from behind its end, so it does not repeat
            self.write(part::SOUND, &[(4, &[0xFF; 4]), (22, &[0xFF; 2])])?;
        }
        Ok(())
    }

    fn set_opus(&mut self, opus: Opus) -> Result<()> {
        let mut pages = Pages::default();
        for packet in &opus.packets {
            pages.add(packet, opus::samples(packet)?)?;
        }
        // the last packet has a start too
        let last = opus.packets.last().map_or(Ok(0), |packet| opus::samples(packet))?;
        pages.starts.push((pages.at - last) as u32);
        self.set_length(opus.length() as usize)?;
        self.set(part::STARTS, || Ok(pages.starts.iter().flat_map(|start| start.to_le_bytes()).collect()))?;
        self.set(part::LOUDNESS, || {
            let sound = opus.decode()?;
            Ok(loudness(sound.whole().chunks_exact(sound.channels).map(|frame| frame.iter().copied().max_by_key(|sample| sample.unsigned_abs()).unwrap_or(0))))
        })?;
        self.set(part::DATA, || Ok(pages.finish()))
    }

    /// Writes all channels of music in blocks. Every block has as many packets as there is room for, the same number of
    /// each channel.
    fn set_music(&mut self, channels: &[Opus]) -> Result<()> {
        let size: u32 = self.find(part::MUSIC).and_then(|head| value(&head.bytes, 4)).context("the head of the music is too short")?;
        let size = size as usize;
        let units = |channel: usize, packet: &[u8]| opus::samples(packet).map(|samples| samples * channels[channel].channels() as u64);
        let mut left: Vec<&[Vec<u8>]> = channels.iter().map(|channel| &channel.packets[..]).collect();
        let mut at = vec![0; channels.len()];
        let (mut data, mut starts) = (Vec::new(), Vec::new());
        let before_pages = |pages: usize| (24 * channels.len() + 4 * pages).next_multiple_of(PAGE);
        while left.iter().any(|packets| !packets.is_empty()) {
            data.resize(starts.len() * size, 0);
            starts.push(at.first().copied().unwrap_or(0) as u32);
            let mut pages: Vec<Pages> = at.iter().map(|at| Pages { at: *at, ..Pages::default() }).collect();
            let mut any = false;
            loop {
                let next: Vec<(usize, &Vec<u8>)> = left.iter().enumerate().filter_map(|(channel, packets)| Some((channel, packets.first()?))).collect();
                let count = pages.iter().map(|pages| pages.starts.len()).sum::<usize>() + next.iter().filter(|(channel, packet)| !pages[*channel].has_room(packet)).count();
                if next.is_empty() || before_pages(count) + count * PAGE >= size {
                    break;
                }
                for (channel, packet) in next {
                    pages[channel].add(packet, units(channel, packet)?)?;
                    left[channel] = &left[channel][1..];
                }
                any = true;
            }
            ensure!(any, "there is no room in a block for a packet of each channel");
            for (channel, pages) in pages.iter().enumerate() {
                let mut own = pages.at - at[channel];
                if own > 0 && left[channel].is_empty() {
                    // the last packet does not count
                    own -= channels[channel].packets.last().map_or(Ok(0), |packet| units(channel, packet))?;
                }
                data.extend([u32::MAX, pages.starts.len() as u32, 0, own as u32, 0, 0].iter().flat_map(|number| number.to_le_bytes()));
                at[channel] = pages.at;
            }
            data.extend(pages.iter().flat_map(|pages| &pages.starts).flat_map(|start| start.to_le_bytes()));
            data.resize(data.len().next_multiple_of(PAGE), 0);
            data.extend(pages.into_iter().flat_map(Pages::finish));
        }
        self.write(part::MUSIC, &[(0, &(starts.len() as u32).to_le_bytes())])?;
        self.set(part::STARTS, || Ok(starts.iter().flat_map(|start| start.to_le_bytes()).collect()))?;
        self.set(part::DATA, || Ok(data))
    }
}

/// Opus packets in pages of 2 KiB.
#[derive(Default)]
struct Pages {
    bytes: Vec<u8>,
    /// The first sample or unit of every page.
    starts: Vec<u32>,
    /// The next one.
    at: u64,
}

impl Pages {
    /// The room in the last page. Two bytes are kept for the zero that ends it.
    fn has_room(&self, packet: &[u8]) -> bool {
        PAGE * self.starts.len() - self.bytes.len() >= packet.len() + 4
    }

    fn add(&mut self, packet: &[u8], units: u64) -> Result<()> {
        ensure!((1..=PAGE - 4).contains(&packet.len()), "a packet of {} bytes does not fit into a page", packet.len());
        if !self.has_room(packet) {
            self.bytes.resize(PAGE * self.starts.len(), 0);
            self.starts.push(self.at as u32);
        }
        self.bytes.extend((packet.len() as u16).to_le_bytes());
        self.bytes.extend(packet);
        self.at += units;
        Ok(())
    }

    fn finish(mut self) -> Vec<u8> {
        self.bytes.resize(self.bytes.len().next_multiple_of(PAGE), 0);
        self.bytes
    }
}

/// The packets of a page.
fn packets(page: &[u8]) -> Vec<Vec<u8>> {
    let mut page = Cursor { bytes: page, at: 0 };
    std::iter::from_fn(|| {
        let length = page.get::<u16>().ok().filter(|length| *length > 0)?;
        page.take(length.into()).ok().map(<[u8]>::to_vec)
    }).collect()
}

/// The channels of the music in an entry.
fn music(head: &[u8], data: &[u8], entry: usize) -> Result<Vec<Stream>> {
    let mut head = Cursor { bytes: head, at: 0 };
    let [blocks, size, count] = head.get::<[u32; 3]>()?.map(|number| number as usize);
    ensure!((1..=32).contains(&count) && size >= PAGE, "music with {count} channels in blocks of {size} bytes");
    let about = head.list::<[u8; 16]>(count)?;
    let codec = about[0][12];
    ensure!(codec == OPUS, "music with the codec {codec:#04x}, which cannot be read yet");
    let mut channels = vec![Vec::new(); count];
    for block in data.chunks(size).take(blocks.max(1)) {
        let mut block = Cursor { bytes: block, at: 0 };
        let pages: Vec<usize> = block.list::<[u32; 6]>(count)?.into_iter().map(|channel| channel[1] as usize).collect();
        block.at = (block.at + 4 * pages.iter().sum::<usize>()).next_multiple_of(PAGE);
        for (channel, pages) in channels.iter_mut().zip(pages) {
            channel.extend(block.take(pages.saturating_mul(PAGE))?.chunks(PAGE).flat_map(packets));
        }
    }
    Ok(channels.into_iter().zip(about).enumerate().map(|(channel, (packets, about))| {
        let [hash, units] = value::<[u32; 2]>(&about, 0).unwrap_or_default();
        let mut opus = Opus { packets, samples: None };
        opus.samples = Some(u64::from(units) / opus.channels() as u64);
        Stream { hash, codec, rate: 0, content: Content::Opus(opus), entry, channel: Some(channel), older: None }
    }).collect())
}

/// Twice the loudest sample of every 4096, but not of the first ones. The game's own differ from this by at most 2.
fn loudness(samples: impl Iterator<Item = i16>) -> Vec<u8> {
    let samples: Vec<u16> = samples.map(i16::unsigned_abs).collect();
    let loudest = |part: &[u16]| part.iter().max().map_or(0, |most| most.saturating_mul(2));
    samples.chunks_exact(LOUDNESS_STEP).skip(1).flat_map(|part| loudest(part).to_le_bytes()).collect()
}

/// Shortcut for reading only.
pub fn streams(contents: &[u8]) -> Result<Vec<Stream>> {
    Bank::read(contents)?.streams()
}

#[cfg(test)]
pub mod tests {
    use nyxara_formats::audio::awc::*;
    use nyxara_formats::sound::tests::{loudest, tone};

    /// A sound: its codec, rate, samples and data.
    type Kept = (u8, u16, u32, Vec<u8>);

    fn head(sound: &Kept) -> Vec<u8> {
        let mut head = vec![0; 32];
        for (at, number) in [(0, sound.2), (4, u32::MAX), (8, sound.1.into()), (12, sound.2)] {
            head[at..at + 4].copy_from_slice(&number.to_le_bytes());
        }
        head[28] = sound.0;
        head
    }

    fn part(kind: u8, bytes: Vec<u8>) -> Part<'static> {
        Part { kind, old: None, bytes: bytes.into() }
    }

    /// A bank with these sounds, whose hashes are 0x1000 and so on.
    pub fn bank(flags: u32, sounds: &[Kept]) -> Vec<u8> {
        let entries: Vec<Entry> = sounds.iter().enumerate().map(|(number, sound)| {
            let parts = vec![part(part::SOUND, head(sound)), part(part::LOUDNESS, vec![0; 2]), part(part::DATA, sound.3.clone())];
            Entry { hash: 0x1000 + number as u32, parts }
        }).collect();
        let numbers = if flags & flag::NUMBERS != 0 { (0..=sounds.len() as u32).map(|number| 0xAAAA_0000 + number).collect() } else { Vec::new() };
        Bank { flags: flags | flag::ALWAYS, loaded: (flags & flag::LOADED != 0).then_some(0), numbers, entries, rest: b"rest", head: 0 }.write().unwrap()
    }

    fn pcm(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
    }

    fn page(packets: &[Vec<u8>]) -> Vec<u8> {
        let mut pages = Pages::default();
        packets.iter().for_each(|packet| pages.add(packet, 960).unwrap());
        pages.finish()
    }

    fn content(stream: &Stream) -> &[u8] {
        match &stream.content {
            Content::Pcm(samples) => samples,
            _ => panic!("no samples"),
        }
    }

    fn opus(stream: &Stream) -> &Opus {
        match &stream.content {
            Content::Opus(opus) => opus,
            _ => panic!("no Opus"),
        }
    }

    #[test]
    fn sounds_of_a_bank() {
        let packets = vec![vec![0xF8, 1, 2]; 2];
        let file = bank(0, &[(PCM, 44_100, 4, pcm(&[1, -2, 300, -32768])), (OPUS, 48_000, 1608, page(&packets)), (2, 48_000, 3, vec![1; 12])]);
        let sounds = streams(&file).unwrap();
        assert_eq!(sounds.iter().map(|sound| (sound.hash, sound.codec, sound.rate, sound.length())).collect::<Vec<_>>(), [
            (0x1000, PCM, 44_100, Some((4.0 / 44_100.0, 1))), (0x1001, OPUS, 48_000, Some((1608.0 / 48_000.0, 1))), (0x1002, 2, 48_000, None),
        ]);
        assert_eq!(opus(&sounds[1]), &Opus { packets, samples: Some(1608) });
        let (ending, wav) = sounds[0].file().unwrap().unwrap();
        assert_eq!((ending, &wav[24..28], &wav[44..]), ("wav", &44_100u32.to_le_bytes()[..], content(&sounds[0])));
        assert_eq!(sounds[1].file().unwrap().unwrap().0, "opus");
        assert!(sounds[2].file().unwrap().is_none() && sounds[2].wav().is_err() && sounds[2].fitting(&wav).is_err());
        assert!(streams(&file[..file.len() - 1]).is_err() && streams(b"ADAT\x01\0\0\xFE").is_err() && streams(b"RIFF").is_err());
    }

    #[test]
    fn files_that_did_not_change_give_the_same_bank() {
        let file = bank(flag::LOADED | flag::FIRST_PARTS | flag::NUMBERS, &[(PCM, 8000, 3, pcm(&[5, 6, -7])), (OPUS, 48_000, 648, page(&[vec![0xF8, 9]]))]);
        let mut bank = Bank::read(&file).unwrap();
        assert_eq!(bank.write().unwrap(), file);
        let sounds = bank.streams().unwrap();
        let same = sounds.iter().map(|sound| sound.fitting(&sound.file().unwrap().unwrap().1).unwrap()).enumerate().collect();
        assert!(!bank.replace(same).unwrap());
        assert!([0x1000, 0xAAAA_0000].iter().all(|hash| sounds[0].is_named(*hash)) && sounds[1].is_named(0xAAAA_0001) && !sounds[1].is_named(0x1000));
    }

    #[test]
    fn another_sound() {
        let mut file = bank(0, &[(PCM, 48_000, 10_000, pcm(&[12345; 10_000])), (PCM, 48_000, 4, pcm(&[7, 8, 9, 10]))]);
        // it repeats from the sample 7011
        let at = Bank::read(&file).unwrap().entries[0].parts[0].old.unwrap().0;
        file[at + 4..at + 8].copy_from_slice(&7011u32.to_le_bytes());
        file[at + 22..at + 24].copy_from_slice(&7011u16.to_le_bytes());
        let with = |count: usize| {
            let mut bank = Bank::read(&file).unwrap();
            let sound = bank.streams().unwrap()[0].fitting(&wav_file(1, 48_000, pcm(&vec![777; count]))).unwrap();
            assert!(bank.replace(vec![(0, sound)]).unwrap());
            bank.write().unwrap()
        };
        let new = with(5000);
        assert!(new.len() < file.len() && !new.windows(8).any(|part| part == pcm(&[12345; 4])));
        let bank = Bank::read(&new).unwrap();
        let sounds = bank.streams().unwrap();
        assert_eq!((content(&sounds[0]), content(&sounds[1])), (&pcm(&[777; 5000])[..], &pcm(&[7, 8, 9, 10])[..]));
        let head = &bank.entries[0].parts[0].bytes;
        assert_eq!(value::<[u32; 4]>(head, 0).unwrap(), [5000, u32::MAX, 48_000, 5000]);
        assert_eq!((value::<u16>(head, 22).unwrap(), bank.entries[0].parts[1].bytes.len()), (u16::MAX, 0));
        let longer = with(9000);
        let bank = Bank::read(&longer).unwrap();
        assert_eq!((value::<u32>(&bank.entries[0].parts[0].bytes, 4).unwrap(), &bank.entries[0].parts[1].bytes[..]), (7011, &1554u16.to_le_bytes()[..]));
    }

    #[test]
    fn a_new_sound_goes_where_its_hash_belongs() {
        for flags in [0, flag::LOADED | flag::FIRST_PARTS | flag::NUMBERS] {
            let file = bank(flags, &[(PCM, 44_100, 4, pcm(&[1, -2, 300, -32768])), (PCM, 22_050, 2, pcm(&[5, 6]))]);
            let mut bank = Bank::read(&file).unwrap();
            let new = wav_file(1, 44_100, pcm(&[7, 8, 9]));
            bank.add(0x800, &new).unwrap();
            bank.add(0x1000_0000, &new).unwrap();
            assert!(bank.add(0x1000, &new).is_err() && bank.add(0, &new).is_err() && bank.add(5, b"no sound").is_err());
            let file = bank.write().unwrap();
            let bank = Bank::read(&file).unwrap();
            let sounds = bank.streams().unwrap();
            assert_eq!(sounds.iter().map(|sound| (sound.hash, sound.rate)).collect::<Vec<_>>(), [(0x800, 44_100), (0x1000, 44_100), (0x1001, 22_050), (0x1000_0000, 44_100)]);
            assert_eq!([0, 1, 2, 3].map(|number| content(&sounds[number])), [&pcm(&[7, 8, 9])[..], &pcm(&[1, -2, 300, -32768]), &pcm(&[5, 6]), &pcm(&[7, 8, 9])]);
            assert_eq!(bank.entries[0].find(part::DATA).unwrap().old.unwrap().0 % PAGE, 0);
            if flags != 0 {
                assert_eq!(bank.numbers, [0xAAAA_0000, 0, 0xAAAA_0001, 0xAAAA_0002, 0]);
            }
        }
        assert_eq!([name_hash("0000abcd"), name_hash("FFFFFFFF"), name_hash("beep")], [0xABCD, 0x1FFF_FFFF, joaat("beep") & 0x1FFF_FFFF]);
    }

    #[test]
    fn parts_keep_the_room_between_them() {
        // the second is right behind the first, the third at a multiple of 16, the fourth right behind it, and the last
        // is 9 bytes further than it had to be
        let old = [(part::SOUND, 0x40, 32), (part::LOUDNESS, 0x60, 6), (part::DATA, 0x70, 100), (part::STARTS, 0xD4, 9), (0xBD, 0xE6, 8), (0x5C, 0, 0)];
        let parts = |changed: &[(u8, usize)]| {
            let length = |kind: u8, old: usize| changed.iter().find(|one| one.0 == kind).map_or(old, |one| one.1);
            let parts = old.iter().map(|(kind, at, size)| Part { kind: *kind, old: Some((*at, *size)), bytes: vec![1; length(*kind, *size)].into() }).collect();
            let bank = Bank { flags: flag::ALWAYS, loaded: None, numbers: Vec::new(), entries: vec![Entry { hash: 1, parts }], rest: &[0; 0], head: 0x40 };
            let file = Bank { rest: &[7; 12], ..bank }.write().unwrap();
            assert_eq!(value::<u32>(&file, 12), Some(0x14 + 48 + 12));
            Bank::read(&file).unwrap().entries[0].parts.iter().map(|part| part.old.unwrap()).collect::<Vec<_>>()
        };
        // the head is 0x50 long, so everything is 16 bytes further
        assert_eq!(parts(&[]), [(0x50, 32), (0x70, 6), (0x80, 100), (0xE4, 9), (0xF6, 8), (0, 0)]);
        assert_eq!(parts(&[(part::LOUDNESS, 12)])[2], (0x80, 100));
        assert_eq!(parts(&[(part::DATA, 130)])[3..5], [(0x102, 9), (0x114, 8)]);
        assert_eq!(parts(&[(0x5C, 3)])[5], (0xFE, 3));
    }

    /// Music with two channels, one of them with two channels itself, over several blocks.
    #[test]
    fn music_in_blocks() {
        let packet = |first: u8, number: usize| [vec![first, number as u8], vec![5; 200 + number % 90]].concat();
        let channels = [0xF8, 0xFC].map(|first| Opus { packets: (0..500).map(|number| packet(first, number)).collect(), samples: Some(400_000) });
        let head: Vec<u8> = [&[0, 0x1_0000, 2][..], &[11, 0, 48_000, 0x0B], &[22, 0, 48_000, 0x0B]].concat().into_iter().flat_map(u32::to_le_bytes).collect();
        let mut entry = Entry { hash: 9, parts: vec![part(part::DATA, vec![0; 2]), part(part::STARTS, vec![0; 2]), part(part::MUSIC, head)] };
        for (channel, units) in [(0, 400_000u32), (1, 800_000)] {
            entry.write(part::MUSIC, &[(16 + 16 * channel, &units.to_le_bytes())]).unwrap();
        }
        entry.set_music(&channels).unwrap();
        let file = Bank { flags: flag::ALWAYS, loaded: None, numbers: Vec::new(), entries: vec![entry], rest: &[], head: 0 }.write().unwrap();
        let mut bank = Bank::read(&file).unwrap();
        let sounds = bank.streams().unwrap();
        assert!(sounds.iter().zip(&channels).all(|(sound, channel)| opus(sound) == channel));
        assert_eq!((sounds[0].hash, sounds[1].hash, sounds[1].channel, sounds[1].length()), (11, 22, Some(1), Some((400_000.0 / 48_000.0, 2))));
        let blocks = value::<u32>(&bank.entries[0].find(part::MUSIC).unwrap().bytes, 0).unwrap() as usize;
        assert!(blocks == 5 && bank.entries[0].find(part::STARTS).unwrap().bytes.len() == 4 * blocks);
        // the second channel changes, the first stays
        let new = Opus { packets: vec![packet(0xFC, 3); 40], samples: Some(38_000) };
        bank.replace(vec![(1, Content::Opus(new.clone()))]).unwrap();
        let file = bank.write().unwrap();
        let sounds = streams(&file).unwrap();
        assert!(opus(&sounds[0]) == &channels[0] && opus(&sounds[1]) == &new);
        assert!(sounds[1].fitting(&channels[0].file(1).unwrap()).is_err());
    }

    /// Goes through every bank of the game: written again it is the same, music too, and so is the loudness of sounds.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn the_banks_of_the_game_come_back() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let (mut banks, mut music, mut parted, mut louder) = (0, 0, 0, 0);
        for archive in ctx.archives(&folder).unwrap() {
            for entry in archive.entries.iter().filter(|entry| entry.chunks.is_empty() && entry.cipher.is_none() && (16..=8 << 20).contains(&entry.size)) {
                let Ok(contents) = archive.source.bytes(archive.start + entry.at, entry.size as usize) else { continue };
                if !contents.starts_with(b"ADAT") {
                    continue;
                }
                let place = format!("{}/{:016x}", archive.label, entry.name);
                let bank = Bank::read(&contents).expect(&place);
                assert!(bank.write().expect(&place) == contents, "{place}");
                assert!(bank.entries.is_sorted_by_key(|entry| entry.hash), "{place}");
                banks += 1;
                let sounds = bank.streams().unwrap_or_default();
                for (number, entry) in bank.entries.iter().enumerate() {
                    let own: Vec<&Stream> = sounds.iter().filter(|sound| sound.entry == number).collect();
                    if own.first().is_some_and(|sound| sound.channel.is_some()) {
                        let channels: Vec<Opus> = own.iter().map(|sound| opus(sound).clone()).collect();
                        let mut new = entry.clone();
                        new.set_music(&channels).expect(&place);
                        if let [_] = own[..] {
                            assert!(new.parts.iter().zip(&entry.parts).all(|(new, old)| new.bytes == old.bytes), "{place}: {number}");
                            music += 1;
                        } else {
                            // the game begins blocks in the middle of a page, so only the packets are the same
                            let [head, data] = [part::MUSIC, part::DATA].map(|kind| &new.find(kind).unwrap().bytes[..]);
                            assert!(self::music(head, data, 0).unwrap().iter().zip(&channels).all(|(new, old)| opus(new) == old), "{place}: {number}");
                            parted += 1;
                        }
                    } else if let ([Stream { content: Content::Pcm(samples), .. }], Some(old)) = (&own[..], entry.find(part::LOUDNESS)) {
                        let new = loudness(samples.chunks_exact(2).map(|sample| i16::from_le_bytes([sample[0], sample[1]])));
                        let off = |(new, old): (&[u8], &[u8])| u16::from_le_bytes([new[0], new[1]]).abs_diff(u16::from_le_bytes([old[0], old[1]])) <= 2;
                        assert!(new.len() == old.bytes.len() && new.chunks(2).zip(old.bytes.chunks(2)).all(off), "{place}: {number}");
                        louder += 1;
                    }
                }
            }
        }
        println!("{banks} banks are the same, {music} pieces of music too; {parted} of several channels have the same packets; the loudness of {louder} sounds is right");
        assert!(banks > 0);
    }

    /// Two sounds are added to a bank of a prop, and one of the music of the menu is replaced.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn a_tone_in_banks_of_the_game() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let read = |path: &str| ctx.read(&format!("{}/audio.rpf/sfx/{path}", folder.display())).unwrap();
        let file = tone(44_100, 2, 3.0).wav();
        let is_tone = |sound: &Stream| {
            let sound = opus(sound).decode().unwrap();
            let seconds = (sound.samples.len() / sound.channels) as f32 / sound.rate as f32;
            assert!((2.99..3.01).contains(&seconds) && (0.45..0.56).contains(&loudest(&sound)), "{seconds} {}", loudest(&sound));
        };

        let contents = read("core.props.rpf/p0128_plastic_mouse.awc");
        let mut bank = Bank::read(&contents).unwrap();
        assert!([flag::LOADED, flag::NUMBERS, flag::FIRST_PARTS].iter().all(|flag| bank.flags & flag != 0));
        let old = bank.streams().unwrap();
        let hash = name_hash("nyxara_test_tone");
        bank.add(hash, &file).unwrap();
        bank.add(1, &file).unwrap();
        let written = bank.write().unwrap();
        let new = Bank::read(&written).unwrap();
        let sounds = new.streams().unwrap();
        assert!(sounds.len() == old.len() + 2 && sounds.is_sorted_by_key(|sound| sound.hash));
        for sound in &sounds {
            match old.iter().find(|old| old.hash == sound.hash) {
                Some(old) => assert!(opus(old) == opus(sound)),
                None => is_tone(sound),
            }
        }
        let [before, after] = [(&contents, &bank), (&written, &new)].map(|(file, bank)| &file[..bank.loaded.unwrap() as usize]);
        assert!(after.len() > before.len() || new.loaded.unwrap() as usize <= written.len());
        assert_eq!(after[after.len() - 64..], before[before.len() - 64..]);

        let contents = read("core.streams.rpf/02d70d891ec849a9");
        let mut bank = Bank::read(&contents).unwrap();
        let old = bank.streams().unwrap();
        let sound = old[0].fitting(&file).unwrap();
        bank.replace(vec![(0, sound)]).unwrap();
        let written = bank.write().unwrap();
        let sounds = streams(&written).unwrap();
        is_tone(&sounds[0]);
        assert!(sounds.len() == old.len() && sounds[1..].iter().zip(&old[1..]).all(|(new, old)| opus(new) == opus(old)));
    }
}
