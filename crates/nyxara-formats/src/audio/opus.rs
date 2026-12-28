//! Opus, the form of most of the game's sounds: packets of at most 120 ms each at 48,000 samples a second. The game has
//! them bare, a file (`.opus`) has them in Ogg pages.

use nyxara_core::error::{anyhow, bail, ensure, Context, Result};
use nyxara_formats::sound::Sound;
use ogg::{PacketReader, PacketWriteEndInfo, PacketWriter};
use std::io::Cursor;

pub const RATE: u32 = 48_000;

/// An encoder begins with this many samples that are not part of the sound. The game has no place to say how many, so
/// they are always as many as the usual encoder has.
pub const LEAD: u16 = 312;

/// The samples of a packet that is encoded here: 20 ms.
const FRAME: usize = 960;
/// More than a packet can have.
const LONGEST: usize = 5760;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opus {
    pub packets: Vec<Vec<u8>>,
    /// How many samples each channel has, without those before the sound, if that is known.
    pub samples: Option<u64>,
}

/// The samples of a packet for each channel. Its first byte tells the length of its frames, and how many there are.
pub fn samples(packet: &[u8]) -> Result<u64> {
    let first = packet.first().context("an Opus packet without anything")?;
    let sort = first >> 3;
    let frame = match sort {
        // for speech: 10 to 60 ms
        0..=11 => [480, 960, 1920, 2880][sort as usize % 4],
        // for both: 10 or 20 ms
        12..=15 => [480, 960][sort as usize % 2],
        // for music: 2.5 to 20 ms
        _ => 120 << (sort % 4),
    };
    let frames = match first & 3 {
        0 => 1,
        3 => u64::from(packet.get(1).context("an Opus packet that ends too early")? & 0x3F),
        _ => 2,
    };
    Ok(frames * frame)
}

impl Opus {
    pub fn channels(&self) -> usize {
        let stereo = |packet: &Vec<u8>| packet.first().is_some_and(|first| first & 4 != 0);
        if self.packets.first().is_some_and(stereo) { 2 } else { 1 }
    }

    /// The samples of the sound itself for each channel.
    pub fn length(&self) -> u64 {
        let all: u64 = self.packets.iter().filter_map(|packet| samples(packet).ok()).sum();
        let most = all.saturating_sub(LEAD.into());
        self.samples.map_or(most, |told| if told <= most { told } else { most })
    }

    pub fn decode(&self) -> Result<Sound> {
        let channels = self.channels();
        let kind = if channels == 2 { ropus::Channels::Stereo } else { ropus::Channels::Mono };
        let mut decoder = ropus::Decoder::new(RATE, kind).map_err(|error| anyhow!("the Opus decoder does not start: {error:?}"))?;
        let (mut all, mut some) = (Vec::new(), vec![0i16; LONGEST * channels]);
        for packet in &self.packets {
            let count = decoder.decode(packet, &mut some, ropus::DecodeMode::Normal).map_err(|error| anyhow!("a damaged Opus packet: {error:?}"))?;
            all.extend(some[..count * channels].iter().map(|sample| f32::from(*sample) / 32768.0));
        }
        all.drain(..(usize::from(LEAD) * channels).min(all.len()));
        all.truncate(self.length() as usize * channels);
        Ok(Sound { samples: all, channels, rate: RATE })
    }

    /// Encodes a sound of one or two channels at 48,000 samples a second.
    pub fn encode(sound: &Sound) -> Result<Opus> {
        let kind = match (sound.channels, sound.rate) {
            (1, RATE) => ropus::Channels::Mono,
            (2, RATE) => ropus::Channels::Stereo,
            (channels, rate) => bail!("Opus cannot have {channels} channels at {rate} Hz"),
        };
        let mut encoder = ropus::Encoder::builder(RATE, kind, ropus::Application::Audio).build().map_err(|error| anyhow!("the Opus encoder does not start: {error:?}"))?;
        ensure!(encoder.lookahead() as usize == usize::from(LEAD), "the encoder puts {} samples before a sound", encoder.lookahead());
        let length = sound.samples.len() / sound.channels;
        // enough packets for the end of the sound, which comes later by the samples before it
        let count = (length + usize::from(LEAD)).div_ceil(FRAME);
        let (size, mut packet) = (FRAME * sound.channels, vec![0u8; 4000]);
        let packets = (0..count).map(|number| {
            let mut frame: Vec<f32> = sound.samples.iter().skip(number * size).take(size).copied().collect();
            frame.resize(size, 0.0);
            let length = encoder.encode_float(&frame, &mut packet).map_err(|error| anyhow!("the sound cannot be encoded: {error:?}"))?;
            Ok(packet[..length].to_vec())
        }).collect::<Result<Vec<Vec<u8>>>>()?;
        Ok(Opus { packets, samples: Some(length as u64) })
    }

    /// The packets of a file.
    pub fn read(file: &[u8]) -> Result<Opus> {
        let mut reader = PacketReader::new(Cursor::new(file));
        let mut next = || reader.read_packet().context("the file is damaged, cut off, or has several sounds one after another: save it as one Ogg Opus file");
        let head = next()?.filter(|head| head.data.starts_with(b"OpusHead")).context("this is no Ogg Opus file")?;
        let lead: u16 = nyxara_core::resource::value(&head.data, 10).context("the head of the file is too short")?;
        ensure!(
            lead == LEAD,
            "it has {lead} samples before the sound, but the game expects {LEAD}, so everything would be {} samples off: encode it in the usual way (ffmpeg -c:a libopus, without -application lowdelay and with frames of 10 ms or more)",
            lead.abs_diff(LEAD)
        );
        next()?.filter(|tags| tags.data.starts_with(b"OpusTags")).context("the file has no tags after its head")?;
        let (mut packets, mut end) = (Vec::new(), 0);
        while let Some(packet) = next()? {
            end = packet.absgp_page();
            packets.push(packet.data);
        }
        ensure!(!packets.is_empty(), "there is no sound in this file");
        Ok(Opus { packets, samples: Some(end.saturating_sub(LEAD.into())) })
    }

    /// The sound as a file, with this number for its Ogg stream.
    pub fn file(&self, stream: u32) -> Result<Vec<u8>> {
        const MAKER: &str = concat!("nyxara ", env!("CARGO_PKG_VERSION"));
        // version 1, and no change of volume or order of channels at the end
        let head = [&b"OpusHead\x01"[..], &[self.channels() as u8], &LEAD.to_le_bytes(), &RATE.to_le_bytes(), &[0; 3]].concat();
        let tags = [&b"OpusTags"[..], &(MAKER.len() as u32).to_le_bytes(), MAKER.as_bytes(), &[0; 4]].concat();
        let mut file = Vec::new();
        let mut writer = PacketWriter::new(&mut file);
        for first in [head, tags] {
            writer.write_packet(first, stream, PacketWriteEndInfo::EndPage, 0)?;
        }
        let (mut at, end) = (0, u64::from(LEAD) + self.length());
        let mut packets = self.packets.iter().enumerate().peekable();
        while let Some((number, packet)) = packets.next() {
            at += samples(packet)?;
            let (info, place) = match packets.peek() {
                None => (PacketWriteEndInfo::EndStream, end),
                // about a second
                Some(_) if number % 50 == 49 => (PacketWriteEndInfo::EndPage, at.min(end)),
                Some(_) => (PacketWriteEndInfo::NormalPacket, at.min(end)),
            };
            writer.write_packet(&packet[..], stream, info, place)?;
        }
        drop(writer);
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::audio::opus::*;

    #[test]
    fn the_length_of_packets() {
        let length = |sort: u8, frames: u8| samples(&[sort << 3 | frames, 5]).unwrap();
        // 60 ms for speech, 20 ms for both, 2.5 and 20 ms for music
        assert_eq!([length(3, 0), length(13, 0), length(16, 0), length(31, 0)], [2880, 960, 120, 960]);
        assert_eq!([length(31, 1), length(31, 2), length(31, 3)], [1920, 1920, 4800]);
        assert!(samples(&[]).is_err() && samples(&[0xFB]).is_err());
    }

    #[test]
    fn a_file_and_back() {
        let packet = |number: u8| vec![0xF8, number, 1];
        let opus = Opus { packets: (0..120).map(packet).collect(), samples: Some(100_000) };
        assert_eq!(Opus::read(&opus.file(7).unwrap()).unwrap(), opus);
        // a length that is more than there is does not count
        let long = Opus { samples: Some(200_000), ..opus.clone() };
        assert_eq!((long.length(), long.channels()), (120 * 960 - 312, 1));
        assert_eq!(Opus::read(&long.file(7).unwrap()).unwrap().samples, Some(long.length()));
    }

    #[test]
    fn files_that_do_not_fit() {
        let good = Opus { packets: vec![vec![0xFC, 1, 2]; 3], samples: Some(960) }.file(1).unwrap();
        assert_eq!(Opus::read(&good).unwrap().channels(), 2);
        let why = |file: &[u8]| format!("{:#}", Opus::read(file).unwrap_err());
        assert!(why(&good[..good.len() - 2]).contains("save it as one Ogg Opus file"));
        for other in [&b""[..], b"RIFF", b"ID3\x04 and a song"] {
            assert!(why(other).contains("Ogg Opus file"), "{}", why(other));
        }
        // another number of samples before the sound, in a file made for that
        let mut other = Vec::new();
        let mut writer = PacketWriter::new(&mut other);
        writer.write_packet(&b"OpusHead\x01\x01\x78\0\x80\xBB\0\0\0\0\0"[..], 1, PacketWriteEndInfo::EndStream, 0).unwrap();
        drop(writer);
        let why = why(&other);
        assert!(why.contains("has 120 samples") && why.contains("192 samples off") && why.contains("-c:a libopus"), "{why}");
    }
}
