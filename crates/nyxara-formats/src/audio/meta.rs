//! What belongs to the game's sounds besides their banks: which sound plays which wave, who says what, the stations of the radio and
//! their songs. A file has objects of one sort, a list of their names and places, and behind it where one object names another.
//!
//! The list goes by hashes, but objects count each other in the order of their places. An object begins with its class.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{value, values, Cursor};
use nyxara_formats::pso::{named, Words};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The first number of every file's data.
const MARK: u32 = 0x045A_88EA;

/// What the files are by their first number.
const SORTS: [(u32, &str); 9] = [(18, "speech"), (20, "synthesizers"), (25, "curves"), (26, "settings"), (41, "categories"), (61, "mixer"), (86, "music"), (166, "sounds"), (581, "objects")];

pub fn is_one(contents: &[u8]) -> bool {
    value(contents, 8) == Some(MARK) && value::<u32>(contents, 0).is_some_and(|sort| SORTS.iter().any(|known| known.0 == sort))
}

struct Object<'a> {
    name: u32,
    bytes: &'a [u8],
}

struct File<'a> {
    sort: u32,
    /// In the order of their places, as they count each other.
    objects: Vec<Object<'a>>,
}

impl<'a> File<'a> {
    fn read(contents: &'a [u8]) -> Result<File<'a>> {
        ensure!(is_one(contents), "this is no file about sounds");
        let mut file = Cursor { bytes: contents, at: 0 };
        let (sort, length) = (file.get::<u32>()?, file.get::<u32>()?);
        let data = file.take(length as usize)?;
        for _ in 0..2 {
            let length = file.get::<u32>()? as usize;
            file.take(length.checked_sub(4).context("a list with less than no length")?)?;
        }
        let count = file.get::<u32>()? as usize;
        let mut places: Vec<[u32; 2]> = file.list(count)?;
        places.sort_unstable_by_key(|place| place[1]);
        let end = |number: usize| places.get(number + 1).map_or(data.len(), |next| next[1] as usize);
        let objects = places.iter().enumerate().map(|(number, [name, at])| Ok(Object { name: *name, bytes: data.get(*at as usize..end(number)).context("an object behind the end")? })).collect::<Result<_>>()?;
        Ok(File { sort, objects })
    }

    /// The object that the number at `at` of another one means.
    fn other(&self, bytes: &[u8], at: usize) -> Option<&Object<'a>> {
        self.objects.get(value::<u32>(bytes, at)? as usize)
    }

    /// The same for a list with its length before it, each item `width` bytes long.
    fn others(&self, bytes: &[u8], at: usize, width: usize, class: u8) -> Vec<&Object<'a>> {
        let count = value::<u32>(bytes, at).unwrap_or(0) as usize;
        if count > bytes.len() / width { return Vec::new(); }
        (0..count).filter_map(|number| self.other(bytes, at + 4 + number * width)).filter(|other| other.bytes.first() == Some(&class)).collect()
    }
}

/// `words` knows names, `waves` those of the sounds in banks.
pub fn to_json(contents: &[u8], words: Words, waves: Words) -> Result<Value> {
    let file = File::read(contents)?;
    let sort = SORTS.iter().find(|known| known.0 == file.sort).map_or("", |known| known.1);
    let list: Value = match file.sort {
        18 => return Ok(speech(&file, words)),
        86 => radio(&file, words),
        166 => file.objects.iter().map(|object| sound(&file, object, words, waves)).collect(),
        // of the others only what each is
        _ => file.objects.iter().map(|object| json!({ "name": named(object.name, words), "class": object.bytes.first(), "size": object.bytes.len() })).collect(),
    };
    Ok(json!({ "sort": sort, if file.sort == 86 { "stations" } else { "objects" }: list }))
}

/// The voices, with what each can say, in how many ways, and in which bank that is. Banks go by a number there.
fn speech(file: &File, words: Words) -> Value {
    let banks: HashMap<u32, u32> = file.objects.iter().filter(|one| one.name < 1 << 16 && one.bytes.len() == 5 && one.bytes[0] == 2).filter_map(|one| Some((one.name, value(one.bytes, 1)?))).collect();
    let voices: Vec<Value> = file.objects.iter().filter_map(|voice| {
        let count = value::<u32>(voice.bytes, 0).filter(|count| *count > 0)? as usize;
        let rows = voice.bytes.get(4..4 + count.checked_mul(8)?)?;
        let more = value::<u32>(voice.bytes, 4 + rows.len())? as usize;
        let rows: Vec<(u32, [u16; 2])> = rows.chunks_exact(8).filter_map(|row| Some((value(row, 0)?, value(row, 4)?))).collect();
        // other objects could begin with the same number: the lines of a voice go up, and nothing follows them
        if voice.bytes.len() != 8 + 8 * (count + more) || !rows.is_sorted_by_key(|row| row.0) { return None; }
        let lines: Vec<Value> = rows.iter().map(|(line, [bank, takes])| json!({ "line": named(*line, words), "takes": takes, "bank": banks.get(&u32::from(*bank)).map(|bank| named(*bank, words)) })).collect();
        Some(json!({ "voice": named(voice.name, words), "lines": lines }))
    }).collect();
    json!({ "sort": "speech", "voices": voices, "banks": banks.len() })
}

/// A text that is filled up with zeros.
fn text(bytes: &[u8], at: usize, length: usize) -> Option<String> {
    let text = bytes.get(at..at + length)?.split(|byte| *byte == 0).next()?;
    (!text.is_empty() && text.iter().all(|letter| (0x20..0x7F).contains(letter))).then(|| String::from_utf8_lossy(text).into_owned())
}

/// The stations with their lists of songs.
fn radio(file: &File, words: Words) -> Value {
    let [station_class, list_class, songs_class, song_class, about_class, artist_class] = [16u8, 17, 2, 15, 12, 7];
    let song = |song: &&Object| {
        let about = file.other(song.bytes, 0x10).filter(|about| about.bytes.first() == Some(&about_class));
        let artists: Vec<String> = about.map_or(Vec::new(), |about| file.others(about.bytes, 0x60, 8, artist_class)).iter().filter_map(|artist| text(artist.bytes, 5, 0x40)).collect();
        json!({ "song": named(value(song.bytes, 8).unwrap_or(song.name), words), "title": about.and_then(|about| text(about.bytes, 0x0C, 0x40)), "artists": artists })
    };
    let list = |list: &&Object| {
        let mut songs = file.others(list.bytes, 0x48, 4, song_class);
        if let Some(more) = file.other(list.bytes, 0x44).filter(|more| more.bytes.first() == Some(&songs_class)) { songs.extend(file.others(more.bytes, 8, 4, song_class)); }
        json!({ "list": named(list.name, words), "songs": songs.iter().map(song).collect::<Vec<_>>() })
    };
    file.objects.iter().filter(|one| one.bytes.first() == Some(&station_class)).map(|station| {
        json!({ "station": named(station.name, words), "lists": file.others(station.bytes, 0x3C, 12, list_class).iter().map(list).collect::<Vec<_>>() })
    }).collect()
}

/// How many bytes the head of a sound has. Its second byte says which of up to eight groups there are, a byte for each group which
/// of its values. Two values are such bytes themselves, whose own values come last.
fn head(bytes: &[u8]) -> Option<usize> {
    let groups = *bytes.get(1)?;
    let mut at = 2 + groups.count_ones() as usize;
    let mut last = 0;
    let which: Vec<(u32, u8)> = (0..8).filter(|group| groups >> group & 1 == 1).zip(bytes.get(2..at)?.iter().copied()).collect();
    for (group, values) in which {
        for number in (0..8).filter(|number| values >> number & 1 == 1) {
            at += match (group, number) {
                (0, 0 | 2) => { last += 2 * bytes.get(at)?.count_ones() as usize; 1 }
                (1, 0) => 8,
                (2, 4 | 5) | (3, 2) | (4, 5) | (5, 3) => 4,
                (3, 7) | (4, 2 | 7) => 1,
                _ => 2,
            };
        }
    }
    (at + last <= bytes.len()).then_some(at + last)
}

fn sound(file: &File, sound: &Object, words: Words, waves: Words) -> Value {
    let (bytes, class) = (sound.bytes, sound.bytes.first().copied().unwrap_or(0));
    let mut about = json!({ "name": named(sound.name, words), "class": class });
    let name = |one: &Object| named(one.name, words);
    match class {
        // one wave of a bank
        12 => if let Some((bank, wave)) = head(bytes).and_then(|at| Some((value::<u32>(bytes, at)?, value::<u32>(bytes, at + 4)?))) {
            (about["is"], about["bank"], about["wave"]) = ("wave".into(), named(bank, words).into(), waves(wave).unwrap_or_else(|| format!("0x{:08X}", wave & nyxara_core::short::SOUND_BITS)).into());
        },
        // something around another sound
        6 => if let Some(inner) = bytes.len().checked_sub(12).and_then(|at| file.other(bytes, at)) { (about["is"], about["plays"]) = ("around".into(), json!([name(inner)])); },
        // one of many, or all in turn: how many there are is before them
        7 | 8 | 14 => {
            let least = head(bytes).unwrap_or(2);
            let tail = (1..=255usize).take_while(|count| least + 1 + 4 * count <= bytes.len()).find_map(|count| {
                let at = bytes.len() - 4 * count;
                (bytes[at - 1] as usize == count).then(|| values::<u32>(&bytes[at..]).map(|other| file.objects.get(other as usize)).collect::<Option<Vec<_>>>())?
            });
            if let Some(tail) = tail { (about["is"], about["plays"]) = (["in turn", "group", "one of"][match class { 7 => 0, 8 => 1, _ => 2 }].into(), tail.into_iter().map(name).collect()); }
        }
        _ => {}
    }
    about
}

#[cfg(test)]
mod tests {
    use nyxara_core::hash::joaat;
    use nyxara_formats::audio::meta::*;

    /// A file with these objects, which stand in it in this order.
    fn file(sort: u32, objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut data = MARK.to_le_bytes().to_vec();
        let mut places = Vec::new();
        for (name, bytes) in objects {
            places.push([*name, data.len() as u32]);
            data.extend(bytes);
        }
        places.sort_unstable();
        let mut file: Vec<u8> = [sort, data.len() as u32].iter().flat_map(|number| number.to_le_bytes()).collect();
        file.extend(data);
        for number in [4, 4, places.len() as u32].into_iter().chain(places.into_iter().flatten()) { file.extend(number.to_le_bytes()); }
        file
    }

    fn words(hash: u32) -> Option<String> {
        ["hello", "bye", "bank_a", "rosa", "shot", "many", "vibe", "tune", "wave_1"].into_iter().find(|word| joaat(word) == hash || joaat(word) & 0x1FFF_FFFF == hash).map(str::to_string)
    }

    fn numbers(all: &[u32]) -> Vec<u8> {
        all.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    #[test]
    fn who_says_what() {
        let mut lines = [(joaat("hello"), 7u32 | 3 << 16), (joaat("bye"), 9 | 1 << 16)];
        lines.sort_unstable();
        let voice = numbers(&[2, lines[0].0, lines[0].1, lines[1].0, lines[1].1, 0]);
        let bank = [&[2][..], &joaat("bank_a").to_le_bytes()].concat();
        let made = to_json(&file(18, &[(joaat("rosa"), voice), (7, bank)]), &words, &words).unwrap();
        let hello = made["voices"][0]["lines"].as_array().unwrap().iter().find(|line| line["line"] == "hello").unwrap();
        assert_eq!((&made["voices"][0]["voice"], hello), (&json!("rosa"), &json!({ "line": "hello", "takes": 3, "bank": "bank_a" })));
    }

    #[test]
    fn sounds_and_what_they_play() {
        // a head with two groups: a value of 2 bytes and one of 4, and a byte whose one value comes last
        let wave = [&[12, 0b101, 0b1, 0b10001, 0b1][..], &[0; 2], &[0; 4], &[0; 2], &numbers(&[joaat("bank_a"), joaat("wave_1") & 0x1FFF_FFFF]), &[0; 3]].concat();
        let many = [&[14, 0, 9, 9][..], &[2], &numbers(&[0, 2])].concat();
        let around = [&[6, 0][..], &numbers(&[1, 0, u32::MAX])].concat();
        let made = to_json(&file(166, &[(joaat("shot"), wave), (joaat("many"), many), (5, around)]), &words, &words).unwrap();
        assert_eq!(made["objects"], json!([
            { "name": "shot", "class": 12, "is": "wave", "bank": "bank_a", "wave": "wave_1" }, { "name": "many", "class": 14, "is": "one of", "plays": ["shot", "0x00000005"] }, { "name": "0x00000005", "class": 6, "is": "around", "plays": ["many"] },
        ]));
    }

    #[test]
    fn stations_and_songs() {
        let mut station = vec![0u8; 0x3C];
        station[0] = 16;
        station.extend(numbers(&[1, 1, 0, 0]));
        let mut list = vec![0u8; 0x44];
        list[0] = 17;
        list.extend(numbers(&[u32::MAX, 1, 2]));
        let song = [&[15, 0, 0, 0, 0, 0, 0, 0][..], &numbers(&[joaat("tune"), 0, 3])].concat();
        let mut about = vec![0u8; 0x60];
        about[0] = 12;
        about[0x0C..0x10].copy_from_slice(b"Tune");
        about.extend(numbers(&[1, 4, 0]));
        let mut artist = vec![0u8; 76];
        artist[0] = 7;
        artist[5..9].copy_from_slice(b"Band");
        let all = file(86, &[(joaat("vibe"), station), (2, list), (3, song), (4, about), (5, artist)]);
        let made = to_json(&all, &words, &words).unwrap();
        assert_eq!(made["stations"], json!([{ "station": "vibe", "lists": [{ "list": "0x00000002", "songs": [{ "song": "tune", "title": "Tune", "artists": ["Band"] }] }] }]));
        for length in 0..all.len() { let _ = to_json(&all[..length], &words, &words); }
        assert_eq!(to_json(&file(25, &[(1, vec![4, 0])]), &words, &words).unwrap(), json!({ "sort": "curves", "objects": [{ "name": "0x00000001", "class": 4, "size": 2 }] }));
    }
}
