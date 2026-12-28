//! Sound files: reads WAV, FLAC, MP3, Ogg Vorbis and Ogg Opus, and writes WAV.

use nyxara_core::error::{anyhow, bail, ensure, Context, Result};
use nyxara_core::resource::{value, values, Cursor, Value};
use nyxara_formats::opus::Opus;
use std::io;

pub struct Sound {
    /// From -1 to 1. The channels take turns.
    pub samples: Vec<f32>,
    pub channels: usize,
    pub rate: u32,
}

impl Sound {
    /// Reads a file by what is in it. Its name does not matter.
    pub fn read(file: &[u8]) -> Result<Sound> {
        let sound = match file {
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', chunks @ ..] => wav(chunks).context("reading a WAV file"),
            [b'f', b'L', b'a', b'C', ..] => flac(file).context("reading a FLAC file"),
            [b'O', b'g', b'g', b'S', ..] if has(file, b"OpusHead") => Opus::read(file)?.decode(),
            [b'O', b'g', b'g', b'S', ..] if has(file, b"\x01vorbis") => vorbis(file).context("reading an Ogg Vorbis file"),
            // tags, or the eleven bits that start a frame
            [b'I', b'D', b'3', ..] | [0xFF, 0xE0..=0xFF, ..] => mp3(file),
            _ => bail!("this is no sound file that can be read: WAV, FLAC, MP3, Ogg Vorbis and Ogg Opus can"),
        }?;
        ensure!(sound.channels > 0 && sound.rate > 0, "a sound with {} channels at {} Hz", sound.channels, sound.rate);
        Ok(sound)
    }

    /// The same sound with another number of channels, or of samples a second. What is in between two samples is taken
    /// to be on a line from one to the other.
    pub fn fit(self, channels: usize, rate: u32) -> Sound {
        let from = self.channels;
        let mixed: Vec<f32> = match channels {
            _ if channels == from => self.samples,
            1 => self.samples.chunks_exact(from).map(|frame| frame.iter().sum::<f32>() / from as f32).collect(),
            _ => self.samples.chunks_exact(from).flat_map(|frame| (0..channels).map(|channel| frame[channel.min(from - 1)])).collect(),
        };
        if rate == self.rate {
            return Sound { samples: mixed, channels, rate };
        }
        let length = mixed.len() / channels;
        let last = length.saturating_sub(1);
        let wanted = length as u64 * u64::from(rate) / u64::from(self.rate);
        let samples = (0..wanted).flat_map(|number| {
            let at = number as f64 * f64::from(self.rate) / f64::from(rate);
            let (before, part) = (at as usize, at.fract() as f32);
            let [before, after] = [before, before + 1].map(|frame| &mixed[frame.min(last) * channels..][..channels]);
            before.iter().zip(after).map(move |(before, after)| before + (after - before) * part)
        }).collect();
        Sound { samples, channels, rate }
    }

    /// The samples as whole numbers of 16 bits.
    pub fn whole(&self) -> Vec<i16> {
        // what does not fit becomes the nearest that does
        self.samples.iter().map(|sample| (sample * 32768.0).round() as i16).collect()
    }

    /// The sound as a WAV file with samples of 16 bits.
    pub fn wav(&self) -> Vec<u8> {
        wav_file(self.channels as u16, self.rate, self.whole().iter().flat_map(|sample| sample.to_le_bytes()).collect())
    }
}

/// A WAV file of samples with 16 bits.
pub fn wav_file(channels: u16, rate: u32, samples: Vec<u8>) -> Vec<u8> {
    let frame = 2 * channels;
    // the length of a chunk is even, or a byte follows that does not count
    let filled = samples.len().next_multiple_of(2);
    let long = |number: usize| (number as u32).to_le_bytes();
    let form = [[1, 0], channels.to_le_bytes()].concat();
    let sizes = [frame.to_le_bytes(), 16u16.to_le_bytes()].concat();
    let mut file = [
        &b"RIFF"[..], &long(36 + filled), b"WAVEfmt ", &long(16), &form, &rate.to_le_bytes(), &(rate * u32::from(frame)).to_le_bytes(), &sizes, b"data", &long(samples.len()), &samples,
    ].concat();
    file.resize(44 + filled, 0);
    file
}

/// Whether a mark is near the start of a file.
fn has(file: &[u8], mark: &[u8]) -> bool {
    file[..file.len().min(80)].windows(mark.len()).any(|part| part == mark)
}

fn wav(chunks: &[u8]) -> Result<Sound> {
    let mut file = Cursor { bytes: chunks, at: 0 };
    let (mut form, mut data) = (None, None);
    while let Ok(name) = file.take(4) {
        let length = file.get::<u32>()? as usize;
        // some programs do not write the length of the last chunk
        let rest = chunks.len() - file.at;
        let chunk = file.take(length.min(rest))?;
        match name {
            b"fmt " => form = Some(chunk),
            b"data" => data = Some(chunk),
            _ => {}
        }
        file.at += length % 2;
    }
    let (form, data) = form.zip(data).context("it has no sound, or does not tell the form of it")?;
    let ([mut kind, channels], rate) = value::<[u16; 2]>(form, 0).zip(value::<u32>(form, 4)).context("it does not tell the form of the sound")?;
    let bits: u16 = value(form, 14).context("it does not tell the bits of a sample")?;
    if kind == 0xFFFE {
        // the longer form has the kind behind it
        kind = value(form, 24).context("it does not tell the kind of the samples")?;
    }
    fn of<T: Value>(data: &[u8], number: impl Fn(T) -> f32) -> Vec<f32> {
        values::<T>(data).map(number).collect()
    }
    let samples = match (kind, bits) {
        (1, 8) => of(data, |sample: u8| (f32::from(sample) - 128.0) / 128.0),
        (1, 16) => of(data, |sample: i16| f32::from(sample) / 32768.0),
        (1, 24) => of(data, |[low, middle, high]: [u8; 3]| (i32::from_le_bytes([0, low, middle, high]) >> 8) as f32 / 8_388_608.0),
        (1, 32) => of(data, |sample: i32| sample as f32 / 2_147_483_648.0),
        (3, 32) => of(data, |sample: f32| sample),
        (3, 64) => of(data, |sample: f64| sample as f32),
        _ => bail!("samples of the kind {kind} with {bits} bits cannot be read: save it with whole numbers of 8 to 32 bits (PCM) or as float"),
    };
    Ok(Sound { samples, channels: channels.into(), rate })
}

fn flac(file: &[u8]) -> Result<Sound> {
    let mut reader = claxon::FlacReader::new(io::Cursor::new(file))?;
    let about = reader.streaminfo();
    let most = (1i64 << (about.bits_per_sample - 1)) as f32;
    let samples = reader.samples().map(|sample| Ok(sample? as f32 / most)).collect::<Result<_>>()?;
    Ok(Sound { samples, channels: about.channels as usize, rate: about.sample_rate })
}

fn vorbis(file: &[u8]) -> Result<Sound> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(io::Cursor::new(file))?;
    let mut sound = Sound { samples: Vec::new(), channels: reader.ident_hdr.audio_channels.into(), rate: reader.ident_hdr.audio_sample_rate };
    while let Some(packet) = reader.read_dec_packet_itl()? {
        sound.samples.extend(packet.into_iter().map(|sample| f32::from(sample) / 32768.0));
    }
    Ok(sound)
}

fn mp3(file: &[u8]) -> Result<Sound> {
    let (head, frames) = puremp3::read_mp3(io::Cursor::new(file)).map_err(|error| anyhow!("reading an MP3 file: {error:?}"))?;
    let channels = head.channels.num_channels();
    // it always gives two
    let samples = frames.flat_map(|(left, right)| [left, right].into_iter().take(channels)).collect();
    Ok(Sound { samples, channels, rate: head.sample_rate.hz() })
}

#[cfg(test)]
pub mod tests {
    use nyxara_formats::audio::sound::*;

    /// A tone of 440 Hz, half as loud as it could be.
    pub fn tone(rate: u32, channels: usize, seconds: f32) -> Sound {
        let sample = |number: usize| 0.5 * (number as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        Sound { samples: (0..(rate as f32 * seconds) as usize).flat_map(|number| vec![sample(number); channels]).collect(), channels, rate }
    }

    pub fn loudest(sound: &Sound) -> f32 {
        sound.samples.iter().fold(0.0, |most, sample| most.max(sample.abs()))
    }

    #[test]
    fn a_tone_stays_a_tone() {
        let sound = Sound::read(&tone(44_100, 2, 1.0).wav()).unwrap();
        assert_eq!((sound.channels, sound.rate, sound.samples.len()), (2, 44_100, 88_200));
        let sound = sound.fit(1, 48_000);
        assert_eq!((sound.channels, sound.rate, sound.samples.len()), (1, 48_000, 48_000));
        let opus = Opus::encode(&sound).unwrap();
        let back = Sound::read(&opus.file(1).unwrap()).unwrap();
        assert_eq!((back.channels, back.samples.len()), (1, 48_000));
        assert!((0.45..0.56).contains(&loudest(&back)), "{}", loudest(&back));
        // at the same place too
        let off = back.samples.iter().zip(&sound.samples).map(|(one, other)| (one - other).abs()).fold(0.0, f32::max);
        assert!(off < 0.05, "{off}");
    }

    #[test]
    fn whole_numbers_come_back_as_they_were() {
        let samples = vec![0, 1, -1, 300, i16::MAX, i16::MIN];
        let file = wav_file(1, 8000, samples.iter().flat_map(|sample| sample.to_le_bytes()).collect());
        let sound = Sound::read(&file).unwrap().fit(1, 8000);
        assert_eq!((sound.whole(), sound.wav()), (samples, file));
        assert_eq!(Sound { samples: vec![1.0, -3.0], channels: 1, rate: 1 }.whole(), [i16::MAX, i16::MIN]);
    }

    #[test]
    fn channels() {
        let sound = |channels, samples: &[f32]| Sound { samples: samples.to_vec(), channels, rate: 4 };
        assert_eq!(sound(2, &[0.0, 1.0, 0.5, 0.5]).fit(1, 4).samples, [0.5, 0.5]);
        assert_eq!(sound(1, &[0.25, 1.0]).fit(2, 4).samples, [0.25, 0.25, 1.0, 1.0]);
        assert_eq!(sound(3, &[0.1, 0.2, 0.3]).fit(2, 4).samples, [0.1, 0.2]);
        assert_eq!(sound(1, &[0.0, 1.0]).fit(1, 8).samples, [0.0, 0.5, 1.0, 1.0]);
        assert!(sound(1, &[]).fit(2, 8).samples.is_empty());
    }

    #[test]
    fn forms_of_wav() {
        let file = |kind: u16, bits: u16, data: &[u8]| {
            let mut file = wav_file(1, 100, data.to_vec());
            file[20..22].copy_from_slice(&kind.to_le_bytes());
            file[34..36].copy_from_slice(&bits.to_le_bytes());
            file
        };
        for (kind, bits, data) in [(1, 8, &[64u8][..]), (1, 16, &[0, 0xC0]), (1, 24, &[0, 0, 0xC0]), (1, 32, &[0, 0, 0, 0xC0]), (3, 32, &(-0.5f32).to_le_bytes()), (3, 64, &(-0.5f64).to_le_bytes())] {
            assert_eq!(Sound::read(&file(kind, bits, data)).unwrap().samples, [-0.5], "{kind} {bits}");
        }
        let why = format!("{:#}", Sound::read(&file(2, 4, &[0])).err().unwrap());
        assert!(why.contains("kind 2 with 4 bits"), "{why}");
        // the longer form, with another chunk before it
        let long = [&[0xFE, 0xFF, 1, 0, 100, 0, 0, 0, 200, 0, 0, 0, 2, 0, 16, 0, 22, 0, 16, 0, 0, 0, 0, 0, 1, 0][..], &[0; 14]].concat();
        let file = [b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x28\0\0\0", &long[..], b"data\xFF\xFF\xFF\xFF\0\xC0"].concat();
        assert_eq!(Sound::read(&file).unwrap().samples, [-0.5]);
        assert!(Sound::read(b"no sound").is_err() && Sound::read(b"RIFF\0\0\0\0WAVE").is_err() && Sound::read(b"").is_err());
    }
}
