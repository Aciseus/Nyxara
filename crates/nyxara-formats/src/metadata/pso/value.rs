//! Plain values: how many bytes they have, and their text.

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::hash::{joaat, joaat_exact};
use nyxara_core::resource::{half, to_half, values};
use nyxara_formats::metadata::pso::Words;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Flag,
    Whole { bytes: usize, signed: bool },
    /// A number of 16 bits with a point.
    Half,
    /// So many numbers with a point, and the bytes they take with what fills them up.
    Floats { count: usize, bytes: usize },
    /// The hash of a name.
    Name,
    /// The number of one of the member's choices.
    Choice { bytes: usize },
    /// Bytes of a kind that is not known.
    Raw { bytes: usize },
}

impl Shape {
    /// The shape of a member of this kind; None for one that holds others, or is not known.
    pub fn of(kind: u8) -> Option<Shape> {
        Some(match kind {
            1 => Shape::Flag,
            16..=23 => Shape::Whole { bytes: 1 << ((kind - 16) / 2), signed: kind % 2 == 0 },
            32 => Shape::Half,
            33 => Shape::Floats { count: 1, bytes: 4 },
            48 => Shape::Floats { count: 2, bytes: 8 },
            49 => Shape::Floats { count: 3, bytes: 16 },
            50 => Shape::Floats { count: 3, bytes: 12 },
            51 | 52 => Shape::Floats { count: 4, bytes: 16 },
            53 => Shape::Floats { count: 12, bytes: 48 },
            54 => Shape::Floats { count: 16, bytes: 64 },
            74 | 75 => Shape::Name,
            96..=98 => Shape::Choice { bytes: 1 << (kind - 96) },
            _ => return None,
        })
    }

    pub fn bytes(self) -> usize {
        match self {
            Shape::Flag => 1,
            Shape::Half => 2,
            Shape::Name => 4,
            Shape::Whole { bytes, .. } | Shape::Floats { bytes, .. } | Shape::Choice { bytes } | Shape::Raw { bytes } => bytes,
        }
    }

    /// The bytes of one number of it: those that stand the other way round in the older form.
    pub fn turned(self) -> usize {
        match self {
            Shape::Floats { .. } => 4,
            Shape::Raw { .. } => 1,
            other => other.bytes(),
        }
    }

    /// The text of the value `bytes`, the lowest byte first. Hashes and choices are given in words where these are known.
    pub fn show(self, bytes: &[u8], choices: &[(i64, u32)], words: Words) -> String {
        match self {
            Shape::Flag => (bytes[0] != 0).to_string(),
            Shape::Whole { signed, .. } => whole(bytes, signed).to_string(),
            Shape::Half => half(u16::from_le_bytes([bytes[0], bytes[1]])).to_string(),
            Shape::Floats { count, .. } => values::<f32>(bytes).take(count).map(|number| number.to_string()).collect::<Vec<_>>().join(", "),
            Shape::Name => {
                let hash = whole(bytes, false) as u32;
                // only a word that `read` makes the same hash of
                Some(hash).filter(|hash| *hash != 0).and_then(words).filter(|word| joaat(word) == hash).unwrap_or_else(|| format!("0x{hash:08X}"))
            }
            Shape::Choice { .. } => {
                let number = whole(bytes, true);
                let word = choices.iter().find(|choice| choice.0 as i128 == number).and_then(|choice| words(choice.1));
                word.unwrap_or_else(|| number.to_string())
            }
            Shape::Raw { .. } => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        }
    }

    /// The bytes that `text` stands for. `old` is what is there now: bytes that no text shows stay as they are.
    pub fn read(self, text: &str, old: &[u8], choices: &[(i64, u32)]) -> Result<Vec<u8>> {
        match self {
            Shape::Flag => match text {
                "true" | "1" => Ok(vec![1]),
                "false" | "0" => Ok(vec![0]),
                _ => bail!("\"{text}\" is neither true nor false"),
            },
            Shape::Whole { bytes, signed } => to_whole(text, bytes, signed),
            Shape::Half => Ok(to_half(float(text, 65504.0)?).to_le_bytes().to_vec()),
            Shape::Floats { count, .. } => {
                let numbers = text.split(',').map(|number| float(number.trim(), f32::MAX)).collect::<Result<Vec<f32>>>()?;
                ensure!(numbers.len() == count, "\"{text}\" has {} numbers instead of {count}", numbers.len());
                let mut new: Vec<u8> = numbers.into_iter().flat_map(f32::to_le_bytes).collect();
                new.extend_from_slice(&old[new.len()..]);
                Ok(new)
            }
            Shape::Name => {
                let hash = text.strip_prefix("0x").and_then(|digits| u32::from_str_radix(digits, 16).ok());
                Ok(hash.unwrap_or_else(|| joaat(text)).to_le_bytes().to_vec())
            }
            Shape::Choice { bytes } => {
                if text.parse::<i128>().is_ok() {
                    return to_whole(text, bytes, true);
                }
                let choice = choices.iter().find(|choice| choice.1 == joaat(text) || choice.1 == joaat_exact(text)).with_context(|| format!("\"{text}\" is none of the choices of this value"))?;
                Ok(choice.0.to_le_bytes()[..bytes].to_vec())
            }
            Shape::Raw { bytes } => {
                let digits = text.as_bytes();
                let pairs = || digits.chunks_exact(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()).collect::<Option<Vec<u8>>>();
                pairs().filter(|_| digits.len() == 2 * bytes).with_context(|| format!("\"{text}\" is not made of {} hexadecimal digits", 2 * bytes))
            }
        }
    }
}

fn whole(bytes: &[u8], signed: bool) -> i128 {
    let below_zero = signed && bytes.last().is_some_and(|byte| *byte >= 0x80);
    let mut all = [if below_zero { 0xFF } else { 0 }; 16];
    all[..bytes.len()].copy_from_slice(bytes);
    i128::from_le_bytes(all)
}

fn to_whole(text: &str, bytes: usize, signed: bool) -> Result<Vec<u8>> {
    let number: i128 = text.parse().ok().with_context(|| format!("\"{text}\" is no whole number"))?;
    let span = 1i128 << (8 * bytes);
    let least = if signed { -span / 2 } else { 0 };
    ensure!((least..least + span).contains(&number), "{text} does not fit: it can be from {least} to {}", least + span - 1);
    Ok(number.to_le_bytes()[..bytes].to_vec())
}

fn float(text: &str, most: f32) -> Result<f32> {
    let number: f32 = text.parse().ok().with_context(|| format!("\"{text}\" is no number"))?;
    ensure!(number.abs() <= most, "{text} does not fit: it can be from -{most:e} to {most:e}");
    Ok(number)
}
