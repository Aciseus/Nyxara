//! Animations: how bones turn and move over time, from the game's animation files (`.zcd`).
//!
//! An animation has at +0x14 the number of its pictures, +0x16 how many a part has, +0x18 how long it is in seconds,
//! +0x40 a list of its parts and +0x50 one of its tracks, each with its length behind it. A track has a bone, what moves
//! and the form of its values (0 four numbers for a turn, 2 three, 4 one), each with 32 bits. Every track has room for
//! four numbers, and what a part tells about are these places, not the tracks.
//!
//! A part has a head of 32 bytes (at +0x0C where its pictures start behind the head, +0x16 how many, +0x18 the bytes of
//! one), then what its channels have in common, then the pictures, each a row of bits. Behind these are eleven numbers:
//! how many channels there are of each sort. The places of the channels follow, those of a sort filled up to a multiple
//! of four.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{value, values, Cursor, Resource};

/// The hashes of `bonerotation` and `bonetranslation`.
pub const ROTATION: u32 = 0x98E1_750C;
pub const TRANSLATION: u32 = 0xF791_A95F;

const HEAD: usize = 0x20;
const SORTS: usize = 11;

/// What a sort of channel is.
mod sort {
    /// A turn that stays: three numbers, the fourth follows from them.
    pub const STILL_TURN: usize = 0;
    /// Three numbers and one number that stay.
    pub const STILL_PLACE: usize = 1;
    pub const STILL: usize = 2;
    /// Each picture has the number itself, in 32 bits.
    pub const PLAIN: usize = 3;
    /// Numbers of a few bits in each picture.
    pub const STEPS: usize = 4;
    /// The same, but they are the places of the values in a list.
    pub const LISTED: usize = 5;
    /// These have no numbers of their own: the first three places of the track have three parts of a turn, and the
    /// channel says which part is missing.
    pub const MISSING_PART: usize = 7;
    /// All four parts are there.
    pub const WHOLE_TURN: usize = 8;
    /// Only how fast the value changes is stored.
    pub const CHANGES: usize = 10;
}

pub struct Track {
    pub bone: u32,
    pub kind: u32,
    pub form: u32,
}

pub struct Animation {
    pub frames: usize,
    pub duration: f32,
    pub tracks: Vec<Track>,
    /// For each picture four numbers for each track. What the file does not tell is no number.
    pub values: Vec<Vec<f32>>,
}

/// The tracks of the animation at `at`, without what they tell: how many pictures and how long, and each bone and what of it moves.
pub fn tracks(contents: &[u8], at: usize) -> Option<Vec<Track>> {
    let file = Resource::new(contents, contents.len());
    let [count, room] = value::<[u16; 2]>(contents, at + 0x58)?;
    let list = (count == room && (1..5000).contains(&count)).then(|| file.pointer(at + 0x50).ok().flatten())??;
    Some(file.list::<[u32; 3]>(list, count as usize).ok()?.into_iter().map(|[bone, kind, form]| Track { bone, kind, form }).collect())
}

/// The animation at `at`, if there is one.
pub fn animation(contents: &[u8], at: usize) -> Result<Option<Animation>> {
    let file = Resource::new(contents, contents.len());
    // the numbers behind a list: how many there are, and how many there is room for
    let list = |at: usize, most: u16| -> Option<(usize, usize)> {
        let [count, room] = value::<[u16; 2]>(contents, at + 8)?;
        (count == room && (1..most).contains(&count)).then_some((file.pointer(at).ok()??, count as usize))
    };
    let (Some((parts, count)), Some((tracks, track_count))) = (list(at + 0x40, 1000), list(at + 0x50, 5000)) else { return Ok(None) };
    let Ok(parts) = file.pointers(parts, count) else { return Ok(None) };
    let Some(parts) = parts.into_iter().collect::<Option<Vec<usize>>>() else { return Ok(None) };
    let [frames, step] = file.get::<[u16; 2]>(at + 0x14)?.map(usize::from);
    let tracks: Vec<Track> = file.list::<[u32; 3]>(tracks, track_count)?.into_iter().map(|[bone, kind, form]| Track { bone, kind, form }).collect();
    let mut all = vec![vec![f32::NAN; 4 * tracks.len()]; frames];
    for (number, part) in parts.into_iter().enumerate() {
        // the last picture of a part is the first one of the next
        let from = (number * step).min(frames);
        let rows = self::part(contents, part, tracks.len()).with_context(|| format!("part {number} of an animation"))?;
        all[from..].iter_mut().zip(rows).for_each(|(to, row)| *to = row);
    }
    Ok(Some(Animation { frames, duration: file.get(at + 0x18)?, tracks, values: all }))
}

/// Up to 56 bits from the bit `at` on, the lowest first. Behind the end there are zeros.
fn bits(bytes: &[u8], at: usize, count: u32) -> u64 {
    let rest = bytes.get(at / 8..).unwrap_or(&[]);
    let mut word = [0; 8];
    let length = rest.len().min(8);
    word[..length].copy_from_slice(&rest[..length]);
    u64::from_le_bytes(word) >> (at % 8) & ((1 << count) - 1)
}

/// A row of numbers with different lengths.
struct Row<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Row<'_> {
    fn next(&mut self, count: u32) -> u64 {
        let number = bits(self.bytes, self.at, count);
        self.at += count as usize;
        number
    }

    /// The number of zeros up to the next one.
    fn zeros(&mut self) -> Result<u32> {
        let mut zeros = 0;
        while self.next(1) == 0 {
            zeros += 1;
            ensure!(self.at < 8 * self.bytes.len(), "the row of bits ends too early");
        }
        Ok(zeros)
    }
}

/// The pictures of a part.
fn part(contents: &[u8], at: usize, tracks: usize) -> Result<Vec<Vec<f32>>> {
    let file = Resource::new(contents, contents.len());
    let start = at + HEAD + file.get::<u32>(at + 0x0C)? as usize;
    let [frames, length] = file.get::<[u16; 2]>(at + 0x16)?.map(usize::from);
    let pictures = file.part(start, frames * length)?;
    let mut lists = Cursor { bytes: contents, at: start + frames * length };
    let counts: [u16; SORTS] = lists.get()?;
    let mut places = Vec::new();
    for count in counts.map(usize::from) {
        let list: Vec<usize> = lists.list::<u16>(count.next_multiple_of(4))?.into_iter().take(count).map(usize::from).collect();
        places.push(list);
    }
    if let Some(unknown) = [6, 9].into_iter().find(|sort| !places[*sort].is_empty()) {
        nyxara_core::error::bail!("it has channels of the sort {unknown}, which cannot be read yet");
    }

    let mut rows = vec![vec![f32::NAN; 4 * tracks]; frames];
    fn put(row: &mut [f32], place: usize, number: f32) -> Result<()> {
        *row.get_mut(place).context("a channel for a track that is not there")? = number;
        Ok(())
    }
    let mut common = Cursor { bytes: &contents[..start], at: at + HEAD };
    for (sort, count) in [(sort::STILL_TURN, 3), (sort::STILL_PLACE, 3), (sort::STILL, 1)] {
        for place in &places[sort] {
            let mut numbers = common.list::<f32>(count)?;
            if sort == sort::STILL_TURN {
                numbers.push(fourth(&numbers));
            }
            for row in &mut rows {
                numbers.iter().enumerate().try_for_each(|(part, number)| put(row, place + part, *number))?;
            }
        }
    }

    // the channels with bits in each picture: how many, and what they stand for
    let mut steps: Vec<(usize, u32, Box<dyn Fn(u64) -> Option<f32>>)> = Vec::new();
    let known = |count: u32| -> Result<u32> {
        ensure!(count <= 32, "numbers of {count} bits");
        Ok(count)
    };
    for place in &places[sort::PLAIN] {
        steps.push((*place, 32, Box::new(|number| Some(f32::from_bits(number as u32)))));
    }
    for place in &places[sort::STEPS] {
        let (count, [scale, offset]) = (known(common.get()?)?, common.get::<[f32; 2]>()?);
        steps.push((*place, count, Box::new(move |step| Some(step as f32 * scale + offset))));
    }
    for place in &places[sort::LISTED] {
        let ([count, each, words], [scale, offset]) = (common.get::<[u32; 3]>()?, common.get::<[f32; 2]>()?);
        let list = common.take(4 * words as usize)?;
        ensure!(known(each)? > 0, "a list of values without bits");
        let list: Vec<f32> = (0..8 * list.len() / each as usize).map(|number| bits(list, number * each as usize, each) as f32 * scale + offset).collect();
        steps.push((*place, known(count)?, Box::new(move |number| list.get(number as usize).copied())));
    }
    for place in &places[sort::CHANGES] {
        let words = value::<u32>(common.bytes, common.at).context("a channel is missing")? as usize;
        let numbers = changes(common.take(4 * words)?, frames)?;
        rows.iter_mut().zip(numbers).try_for_each(|(row, number)| put(row, *place, number))?;
    }
    ensure!(common.at == start, "the channels end {} bytes before the pictures", start - common.at);
    for (number, row) in rows.iter_mut().enumerate() {
        let mut picture = Row { bytes: &pictures[number * length..], at: 0 };
        for (place, count, value) in &steps {
            put(row, *place, value(picture.next(*count)).context("a value that is not in its list")?)?;
        }
    }

    for (sort, channel) in [sort::MISSING_PART, sort::WHOLE_TURN].into_iter().flat_map(|sort| places[sort].iter().map(move |channel| (sort, channel))) {
        let (track, missing) = (channel / 4, channel % 4);
        for row in &mut rows {
            let turn = row.get_mut(4 * track..4 * track + 4).context("a turn of a track that is not there")?;
            if sort == sort::MISSING_PART {
                turn[3] = fourth(&turn[..3]);
                turn[missing..].rotate_right(1);
            }
            let length = turn.iter().map(|part| part * part).sum::<f32>().sqrt();
            if length > 0.0 {
                turn.iter_mut().for_each(|part| *part /= length);
            }
        }
    }
    Ok(rows)
}

/// The fourth part of a turn, all of which have the length 1 together.
fn fourth(parts: &[f32]) -> f32 {
    (1.0 - parts.iter().map(|part| part * part).sum::<f32>()).max(0.0).sqrt()
}

/// The values of a channel that has only the changes of its changes. They are in blocks of 64 pictures, for each of
/// which the head has the first value, and where its changes start. The head also has how many bits these take, for
/// every 8 pictures. The changes themselves are in 8 rows, each picture's in the next one: the words of the rows take
/// turns.
fn changes(channel: &[u8], frames: usize) -> Result<Vec<f32>> {
    let words: Vec<[u8; 4]> = values(channel).collect();
    ensure!(words.len() >= 4, "a channel of {} words", words.len());
    let [for_starts, for_values, low, high] = words[1];
    let [scale, offset] = [words[2], words[3]].map(f32::from_le_bytes);
    let rows = 8 * u16::from_le_bytes([low, high]) as usize;
    let split = words.len().checked_sub(rows).filter(|split| *split >= 4).context("a channel that is shorter than its rows")?;
    let rows: [Vec<u8>; 8] = std::array::from_fn(|row| words[split..].iter().skip(row).step_by(8).flatten().copied().collect());
    ensure!(for_starts <= 32 && for_values <= 32, "a channel with numbers of more than 32 bits");

    let mut head = Row { bytes: words[4..split].as_flattened(), at: 0 };
    let blocks = frames.div_ceil(64);
    let starts: Vec<usize> = (0..blocks).map(|_| head.next(for_starts.into()) as usize).collect();
    let firsts: Vec<i64> = (0..blocks).map(|_| head.next(for_values.into()) as i64).collect();
    let mut out = Vec::with_capacity(frames);
    for (block, (mut at, mut number)) in starts.into_iter().zip(firsts).enumerate() {
        let count = (frames - 64 * block).min(64);
        let mut speed = 0;
        out.push(number as f32 * scale + offset);
        // what follows the first picture, 8 changes at a time
        let mut left = count - 1;
        while left > 0 {
            let width = head.zeros()?;
            ensure!(width <= 32, "changes of {width} bits");
            for row in rows.iter().take(left) {
                let change = bits(row, at, width) as i64;
                // 0, -1, 1, -2, 2 and so on
                speed += (change >> 1) ^ -(change & 1);
                number += speed;
                out.push(number as f32 * scale + offset);
            }
            at += width as usize;
            left = left.saturating_sub(8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::{floats, Put};
    use nyxara_formats::animation::animation::*;

    fn words(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    /// A channel of three pictures: 5, then two more, then one more.
    fn channel() -> Vec<u8> {
        // where the changes start (4 bits), the first value (4 bits), and that each change has 3 bits
        let head = 5 << 4 | 0b1000 << 8;
        words(&[13, 4 | 4 << 8 | 1 << 16, 1f32.to_bits(), 0f32.to_bits(), head, 4, 1, 0, 0, 0, 0, 0, 0])
    }

    #[test]
    fn changes_of_changes() {
        assert_eq!(changes(&channel(), 3).unwrap(), [5.0, 7.0, 8.0]);
        assert_eq!(changes(&channel(), 1).unwrap(), [5.0]);
        assert!(changes(&channel()[..12], 3).is_err() && changes(&words(&[4, 1 << 16, 0, 0]), 3).is_err());
        assert_eq!((bits(&[0xFF, 0x01], 7, 4), bits(&[0xFF], 6, 32)), (3, 3));
    }

    /// An animation of three pictures with a track for each sort of channel.
    #[test]
    fn channels_of_every_sort() {
        let tracks = 8;
        let half = 0.5f32;
        let common = [
            floats(&[0.0, 0.6, 0.0]), floats(&[1.0, 2.0, 3.0]), floats(&[9.0]),
            // steps of 4 bits for three parts of a turn, and for four
            [words(&[4]), floats(&[0.1, 0.0])].concat().repeat(7),
            // a list of four values with 8 bits each, chosen by 2 bits
            words(&[2, 8, 1]), floats(&[half, 1.0]), vec![0, 2, 4, 6],
            channel(),
        ].concat();
        // the number as it is comes first
        let picture = |number: u32| [floats(&[number as f32 - 0.3]), words(&[0x0123_0221u32 & 0x0FFF_FFFF | number << 28])].concat();
        let lists: [&[u16]; SORTS] = [&[0], &[4], &[8], &[28], &[12, 13, 14, 16, 17, 18, 19], &[20], &[], &[12 + 1], &[16], &[], &[24]];
        let mut part = vec![0; HEAD];
        part.put(0x0C, (common.len() as u32).to_le_bytes());
        part.put(0x16, [3, 0, 8, 0]);
        part.extend(&common);
        part.extend([0, 1, 3].map(picture).concat());
        part.extend(lists.iter().flat_map(|list| (list.len() as u16).to_le_bytes()));
        for list in lists {
            part.extend(list.iter().flat_map(|place| place.to_le_bytes()));
            part.resize(part.len() + 2 * (list.len().next_multiple_of(4) - list.len()), 0);
        }
        let mut file = vec![0; 0x100];
        file.put(0x14, [3, 0, 3, 0]);
        file.put(0x18, 0.1f32.to_le_bytes());
        for (at, to, count) in [(0x40, 0x60, 1), (0x50, 0x70, tracks as u8)] {
            file.put_address(at, to);
            file.put(at + 8, [count, 0, count, 0]);
        }
        file.put_address(0x60, 0x100);
        for track in 0..tracks {
            file.put(0x70 + 12 * track, words(&[track as u32 + 1, ROTATION, 0]));
        }
        file.extend(&part);

        let animation = animation(&file, 0).unwrap().unwrap();
        assert_eq!((animation.frames, animation.duration, animation.tracks.len(), animation.tracks[2].bone), (3, 0.1, tracks, 3));
        let near = |row: &[f32], wanted: &[f32]| row.iter().zip(wanted).all(|(one, other)| (one - other).abs() < 1e-5);
        for (number, row) in animation.values.iter().enumerate() {
            assert!(near(row, &[0.0, 0.6, 0.0, 0.8, 1.0, 2.0, 3.0]) && row[7].is_nan() && row[8] == 9.0, "{row:?}");
            // the parts 0.1, 0.2 and 0.2 are the first, the third and the fourth
            let missing = (1.0f32 - 0.09).sqrt();
            assert!(near(&row[12..], &[0.1, missing, 0.2, 0.2]), "{row:?}");
            // 0, 3, 2 and 1 of a tenth, made one long
            let long = 14f32.sqrt();
            assert!(near(&row[16..], &[0.0, 3.0 / long, 2.0 / long, 1.0 / long]), "{row:?}");
            assert_eq!((row[20], row[24], row[28]), ([1.0, 2.0, 4.0][number], [5.0, 7.0, 8.0][number], [-0.3, 0.7, 2.7][number]));
        }
        assert!(self::animation(&file, 8).unwrap().is_none() && self::animation(&file[..file.len() - 40], 0).is_err());
    }

    /// Someone walks: three animations of different speed for the body, the head and the fingers.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn a_walk_of_the_game() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let file = "anim.rpf/anim/ingame/gameplay/locomotion/clip_female_generic.rpf/gameplay@locomotion@female_generic@normal@standing@high_heel@var_01@walk@stance_neutral.zcd";
        let contents = ctx.read(&format!("{}/{file}", folder.display())).unwrap();
        let all: Vec<Animation> = (0..contents.len() - 0x60).step_by(8).filter_map(|at| animation(&contents, at).unwrap()).collect();
        assert_eq!(all.iter().map(|one| (one.tracks.len(), one.frames, ((one.frames - 1) as f32 / one.duration).round())).collect::<Vec<_>>(), [(142, 565, 30.0), (6, 285, 15.0), (38, 195, 10.0)]);
        for one in &all {
            for (number, track) in one.tracks.iter().enumerate() {
                let count = [4, 1, 3].get(track.form as usize).copied().unwrap_or(1);
                for row in &one.values {
                    let row = &row[4 * number..][..count];
                    assert!(row.iter().all(|number| number.is_finite()));
                    if (track.kind, track.form) == (ROTATION, 0) {
                        assert!((row.iter().map(|part| part * part).sum::<f32>() - 1.0).abs() < 0.01);
                    }
                }
            }
        }
    }
}
