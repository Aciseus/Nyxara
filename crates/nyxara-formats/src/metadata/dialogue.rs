//! Who says what. The game's data has the conversations of each mission: the characters in it, and the lines in the order they are
//! said. A line has the label of its text, a cue, and which take of the cue it is; cue and take are the name of its sound.
//!
//! The sorts of these records have no known names, so a conversation is known by what it has in it. Who says a line is clear where one
//! character is alone. Else the line says the place of its character in the conversation, or only the voice, which is somebody's
//! whom it belongs to where that character talks alone.

use nyxara_core::error::Result;
use nyxara_core::hash::{joaat, joaat_exact};
use nyxara_core::short::SOUND_BITS;
use nyxara_formats::pso::{self, Words};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Fields whose names nobody knows, by their hashes.
mod field {
    pub const CHARACTERS: u32 = 0x827F_53FD;
    /// The place of a character, and the one of the character who says a line.
    pub const PLACE: u32 = 0xBD69_15B4;
    pub const SAID_BY: u32 = 0x5951_9816;
    pub const VOICE: u32 = 0x7F3E_EBB0;
    /// What a line is made of: texts with their cues.
    pub const TEXTS: u32 = 0x53C6_B42D;
    pub const LABEL: u32 = 0x66FB_3A21;
}

/// A line as its file has it.
struct Found {
    label: String,
    sound: String,
    voice: Option<u32>,
    place: Option<u32>,
    /// Everybody in its conversation, each with a place.
    around: Vec<(Option<u32>, u32)>,
    from: usize,
}

/// A line and who says it, if that is clear.
#[derive(Debug)]
pub struct Line {
    pub label: String,
    /// The name of its sound; banks have the hash of it.
    pub sound: String,
    pub speaker: Option<u32>,
    from: usize,
}

impl Line {
    /// The number that its sound has in a bank.
    pub fn hash(&self) -> u32 {
        joaat(&self.sound) & SOUND_BITS
    }
}

/// The conversations of many files.
#[derive(Default)]
pub struct Talk {
    files: Vec<String>,
    found: Vec<Found>,
}

fn part(record: &Value, name: u32) -> Option<&Value> {
    record.get(format!("0x{name:08X}"))
}

/// A number, or the hash of a name.
fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::String(text) => u32::from_str_radix(text.strip_prefix("0x")?, 16).ok(),
        value => value.as_u64()?.try_into().ok(),
    }
}

fn text(value: Option<&Value>) -> Option<&str> {
    value?.as_str().filter(|text| !text.is_empty())
}

impl Talk {
    /// What a file has of it. `first` is the length of its first block, `path` where it is.
    pub fn of(contents: &[u8], first: usize, path: &str) -> Result<Talk> {
        let mut talk = Talk { files: vec![path.to_string()], ..Talk::default() };
        let cue = joaat_exact("Context");
        let marks = [cue.to_le_bytes(), cue.to_be_bytes()];
        // most files have no such field, and need not be read
        if !contents.windows(4).any(|four| marks.iter().any(|mark| mark == four)) { return Ok(talk); }
        // without words every field is called by its hash
        if let Some(all) = pso::to_json(contents, first, &|_| None)? { talk.look(&all["root"], &[]); }
        Ok(talk)
    }

    fn look(&mut self, value: &Value, around: &[(Option<u32>, u32)]) {
        let record = match value {
            Value::Array(items) => return items.iter().for_each(|item| self.look(item, around)),
            Value::Object(record) => record,
            _ => return,
        };
        let own: Option<Vec<_>> = part(value, field::CHARACTERS).and_then(Value::as_array).map(|people| {
            people.iter().filter_map(|one| Some((number(part(one, field::PLACE)), number(part(one, joaat_exact("CharacterName")))?))).collect()
        });
        let around = own.as_deref().unwrap_or(around);
        let take = number(part(value, joaat_exact("Variation"))).filter(|take| *take > 0);
        let texts = part(value, field::TEXTS).and_then(Value::as_array);
        for (one, take) in texts.into_iter().flatten().filter_map(|one| Some((one, take?))) {
            let (Some(label), Some(cue)) = (text(part(one, field::LABEL)), text(part(one, joaat_exact("Context")))) else { continue };
            self.found.push(Found {
                label: label.into(), sound: format!("{cue}_{take:02}"), voice: number(part(value, field::VOICE)), place: number(part(value, field::SAID_BY)), around: around.to_vec(), from: self.files.len() - 1,
            });
        }
        record.values().for_each(|inner| self.look(inner, around));
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    pub fn join(&mut self, other: Talk) {
        let before = self.files.len();
        self.files.extend(other.files);
        self.found.extend(other.found.into_iter().map(|found| Found { from: found.from + before, ..found }));
    }

    /// Where a line is from.
    pub fn file(&self, line: &Line) -> &str {
        &self.files[line.from]
    }

    /// Each line once, in the order of the files.
    pub fn lines(&self) -> Vec<Line> {
        let people = |found: &Found| found.around.iter().map(|one| one.1).collect::<BTreeSet<u32>>();
        let mut voices: HashMap<u32, BTreeSet<u32>> = HashMap::new();
        for found in &self.found {
            let people = people(found);
            if let (Some(voice), 1) = (found.voice, people.len()) { voices.entry(voice).or_default().extend(people); }
        }
        let speaker = |found: &Found| {
            let people = people(found);
            if people.len() < 2 { return people.first().copied(); }
            if let Some(place) = found.place { return found.around.iter().find(|one| one.0 == Some(place)).map(|one| one.1); }
            let mut here = voices.get(&found.voice?)?.intersection(&people);
            here.next().copied().filter(|_| here.next().is_none())
        };
        let name = |found: &Found| (found.label.to_ascii_lowercase(), found.sound.to_ascii_lowercase());
        // the same record can be reached outside of its conversation as well, where nobody is around
        let inside: HashSet<_> = self.found.iter().filter(|found| !found.around.is_empty()).map(name).collect();
        let mut seen = HashSet::new();
        self.found.iter().filter(|found| !found.around.is_empty() || !inside.contains(&name(found))).filter_map(|found| {
            let speaker = speaker(found);
            seen.insert((name(found), speaker)).then(|| Line { label: found.label.clone(), sound: found.sound.clone(), speaker, from: found.from })
        }).collect()
    }

    /// The lines as JSON. `texts` knows what labels say, `banks` in which banks a sound is.
    pub fn as_json(&self, words: Words, texts: impl Fn(&str) -> Option<String>, banks: impl Fn(u32) -> Vec<String>) -> Vec<Value> {
        self.lines().iter().map(|line| json!({
            "label": line.label, "text": texts(&line.label), "speaker": line.speaker.map(|who| pso::named(who, words)), "sound": line.sound, "hash": format!("{:08x}", line.hash()), "banks": banks(line.hash()), "from": self.file(line),
        })).collect()
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::metadata::dialogue::*;

    fn record(fields: &[(u32, Value)]) -> Value {
        Value::Object(fields.iter().map(|(name, value)| (format!("0x{name:08X}"), value.clone())).collect())
    }

    fn person(who: u32, place: Option<u32>) -> Value {
        record(&[(joaat_exact("CharacterName"), format!("0x{who:08X}").into()), (field::PLACE, place.into())])
    }

    fn line(label: &str, take: u32, voice: u32, place: Option<u32>) -> Value {
        let text = record(&[(field::LABEL, label.into()), (joaat_exact("Context"), format!("CUE_{label}").into())]);
        record(&[(joaat_exact("Variation"), take.into()), (field::VOICE, format!("0x{voice:08X}").into()), (field::SAID_BY, place.into()), (field::TEXTS, json!([text]))])
    }

    fn conversation(people: Vec<Value>, lines: Vec<Value>) -> Value {
        record(&[(field::CHARACTERS, people.into()), (1, lines.into())])
    }

    fn talk(all: &Value) -> Talk {
        let mut talk = Talk { files: vec!["a".into()], ..Talk::default() };
        talk.look(all, &[]);
        talk
    }

    #[test]
    fn who_says_a_line() {
        let all = json!([
            conversation(vec![person(100, None)], vec![line("ALONE", 1, 7, None), line("AGAIN", 2, 7, None)]),
            conversation(vec![person(200, None)], vec![line("OTHER", 1, 8, None)]),
            // of two, by the voice; nobody is known for the third voice
            conversation(vec![person(100, None), person(200, None)], vec![line("BY_VOICE", 1, 8, None), line("NOBODY", 3, 9, None)]),
            // by the place, whatever the voice is
            conversation(vec![person(100, Some(4)), person(200, Some(1))], vec![line("BY_PLACE", 1, 8, Some(4)), line("NO_PLACE", 1, 8, Some(2))]),
            // once more, outside
            line("ALONE", 1, 7, None), line("LOOSE", 1, 7, None), line("NO_TAKE", 0, 7, None),
        ]);
        let found = talk(&all);
        let who: Vec<_> = found.lines().into_iter().map(|line| (line.label, line.speaker)).collect();
        let right = [("ALONE", Some(100)), ("AGAIN", Some(100)), ("OTHER", Some(200)), ("BY_VOICE", Some(200)), ("NOBODY", None), ("BY_PLACE", Some(100)), ("NO_PLACE", None), ("LOOSE", None)];
        assert_eq!(who, right.map(|(label, who)| (label.to_string(), who)));
        assert_eq!((&found.lines()[1].sound[..], found.lines()[1].hash()), ("CUE_AGAIN_02", joaat("cue_again_02") & SOUND_BITS));
    }

    #[test]
    fn files_are_joined() {
        let mut all = talk(&conversation(vec![person(1, None)], vec![line("A", 1, 7, None)]));
        let mut other = talk(&conversation(vec![person(1, None), person(2, None)], vec![line("B", 1, 7, None)]));
        other.files = vec!["b".into()];
        all.join(other);
        let made = all.as_json(&|hash| (hash == 1).then(|| "rosa".into()), |label| (label == "B").then(|| "Hello.".into()), |_| vec!["voices.rpf/b.awc".into()]);
        assert_eq!(made[1], json!({ "label": "B", "text": "Hello.", "speaker": "rosa", "sound": "CUE_B_01", "hash": format!("{:08x}", joaat("cue_b_01") & SOUND_BITS), "banks": ["voices.rpf/b.awc"], "from": "b" }));
        assert!(Talk::of(b"no such field in here", 0, "c").unwrap().is_empty());
    }
}
