//! Names behind the short hashes that the game's files use inside: fields of game data, parameters of shaders, sounds. A hash
//! of 32 bits fits by chance now and then, so each name is kept with where it comes from, and the best source wins.
//! `nyxara-index` finds the names (`words.rs` there); this keeps them, in a list beside the one of file names.

use nyxara_core::error::{Context, Result};
use nyxara_core::hash::{joaat, joaat_exact};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Where a name was found, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// The game's program.
    Program,
    /// What stands in a file of the game.
    File,
    /// Made up from known names, and there are far more hits than chance gives.
    MadeUp,
    /// A list that somebody else made.
    List,
}

/// What a name is one of. A hash can have another name for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Any,
    Shader,
    Param,
    Field,
    Sound,
}

const SOURCES: [(Source, &str); 4] = [(Source::Program, "program"), (Source::File, "file"), (Source::MadeUp, "made"), (Source::List, "list")];
const KINDS: [(Kind, &str); 5] = [(Kind::Any, "any"), (Kind::Shader, "shader"), (Kind::Param, "param"), (Kind::Field, "field"), (Kind::Sound, "sound")];

/// The bits of a sound's hash; those above mean something else.
pub const SOUND_BITS: u32 = (1 << 29) - 1;

struct Known {
    source: Source,
    kind: Kind,
    name: String,
}

#[derive(Default)]
pub struct Short {
    known: HashMap<u32, Vec<Known>>,
    /// The hash with large and small letters told apart, of names that have large ones.
    exact: HashMap<u32, String>,
    sounds: HashMap<u32, Vec<Known>>,
    pub path: Option<PathBuf>,
}

fn best(known: &[Known], kind: Kind) -> Option<&Known> {
    known.iter().min_by_key(|one| (one.kind != kind && one.kind != Kind::Any, one.source, one.kind != kind, one.name.len()))
}

fn spelling(name: &str) -> (bool, &str) {
    let has = |test: fn(&u8) -> bool| name.as_bytes().iter().any(test);
    (!(has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase)), name)
}

impl Short {
    /// The list that belongs to this list of file names.
    pub fn beside(names: &Path) -> PathBuf {
        names.with_file_name("words.txt")
    }

    /// Reads the list at `path`, which does not have to be there yet. What is not understood in it is left out.
    pub fn load(path: &Path) -> Result<Short> {
        let text = match std::fs::read_to_string(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            other => other.with_context(|| format!("reading {}", path.display()))?,
        };
        let mut all = Short { path: Some(path.into()), ..Short::default() };
        for line in text.lines() {
            let mut parts = line.splitn(3, '\t');
            let (source, kind, name) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            let source = SOURCES.iter().find(|known| known.1 == source).map(|known| known.0);
            let kind = KINDS.iter().find(|known| known.1 == kind).map(|known| known.0);
            if let (Some(source), Some(kind)) = (source, kind) { all.add(name, source, kind); }
        }
        Ok(all)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut lines: Vec<String> = self.known.values().chain(self.sounds.values()).flatten().map(|one| {
            let source = SOURCES.iter().find(|known| known.0 == one.source).map_or("", |known| known.1);
            let kind = KINDS.iter().find(|known| known.0 == one.kind).map_or("", |known| known.1);
            format!("{source}\t{kind}\t{}\n", one.name)
        }).collect();
        lines.sort_unstable();
        path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, lines.concat())).with_context(|| format!("writing {}", path.display()))
    }

    /// Keeps a name. Returns whether its hash had none for this kind, or one from a worse source.
    pub fn add(&mut self, name: &str, source: Source, kind: Kind) -> bool {
        if name.is_empty() || name.len() > 200 || name.contains(['\t', '\n', '\r']) {
            return false;
        }
        let known = match kind {
            Kind::Sound => self.sounds.entry(joaat(name) & SOUND_BITS).or_default(),
            _ => {
                if name.bytes().any(|letter| letter.is_ascii_uppercase()) { self.exact.entry(joaat_exact(name)).or_insert_with(|| name.into()); }
                self.known.entry(joaat(name)).or_default()
            }
        };
        match known.iter_mut().find(|one| one.kind == kind) {
            // of two spellings from one source the one that tells words apart, always the same one
            Some(old) if old.source == source => {
                if spelling(name) < spelling(&old.name) { old.name = name.into(); }
                false
            }
            Some(old) if old.source < source => false,
            Some(old) => { *old = Known { source, kind, name: name.into() }; true }
            None => { known.push(Known { source, kind, name: name.into() }); true }
        }
    }

    /// The name of this hash as one of `kind`. One of another kind is better than none.
    pub fn get(&self, hash: u32, kind: Kind) -> Option<&str> {
        if kind == Kind::Sound {
            return best(self.sounds.get(&(hash & SOUND_BITS))?, kind).map(|one| &one.name[..]);
        }
        self.known.get(&hash).and_then(|known| best(known, kind)).map(|one| &one.name[..]).or_else(|| self.exact.get(&hash).map(|name| &name[..]))
    }

    /// Where the name that `get` gives comes from.
    pub fn source(&self, hash: u32, kind: Kind) -> Option<Source> {
        let known = if kind == Kind::Sound { self.sounds.get(&(hash & SOUND_BITS)) } else { self.known.get(&hash) };
        best(known?, kind).map(|one| one.source)
    }

    /// The names whose hash tells large letters from small ones, with it.
    pub fn exact(&self) -> impl Iterator<Item = (u32, &str)> {
        self.exact.iter().map(|(hash, name)| (*hash, &name[..]))
    }

    /// All names, those of sounds or the others.
    pub fn all(&self, sounds: bool) -> impl Iterator<Item = &str> {
        if sounds { &self.sounds } else { &self.known }.values().flatten().map(|one| &one.name[..])
    }

    /// How many names there are from each source.
    pub fn counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        self.known.values().chain(self.sounds.values()).flatten().for_each(|one| counts[one.source as usize] += 1);
        counts
    }

    pub fn len(&self) -> usize {
        self.counts().iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty() && self.sounds.is_empty()
    }
}

/// Whether so many hits say something. With `tried` names, `wanted` hashes and `space` possible ones, some fit by chance; made-up
/// names count only if there are many times as many.
pub fn is_no_chance(hits: usize, tried: u64, wanted: usize, space: u64) -> bool {
    let chance = tried as f64 * wanted as f64 / space as f64;
    hits > 0 && hits as f64 >= 10.0 * chance
}

#[cfg(test)]
mod tests {
    use nyxara_core::short::*;
    use nyxara_core::testing::Folder;

    #[test]
    fn the_best_source_wins() {
        let mut short = Short::default();
        assert!(short.add("Health", Source::List, Kind::Field) && short.add("health", Source::Program, Kind::Field) && !short.add("HEALTH", Source::File, Kind::Field));
        assert_eq!((short.get(joaat("health"), Kind::Field), short.source(joaat("health"), Kind::Field)), (Some("health"), Some(Source::Program)));
        // for its own kind first, whatever the source, then any
        assert!(short.add("heaLth", Source::List, Kind::Param));
        assert_eq!([Kind::Param, Kind::Shader].map(|kind| short.get(joaat("health"), kind)), [Some("heaLth"), Some("health")]);
        assert_eq!(short.get(1, Kind::Any), None);
        assert!(!short.add("HeaLth", Source::List, Kind::Param) && short.get(joaat("health"), Kind::Param) == Some("HeaLth"));
        assert!(!short.add("", Source::File, Kind::Any) && !short.add("a\tb", Source::File, Kind::Any) && short.len() == 2);
        assert_eq!(short.get(joaat_exact("heaLth"), Kind::Any), Some("heaLth"));
    }

    #[test]
    fn sounds_have_hashes_of_their_own() {
        let mut short = Short::default();
        assert!(short.add("horn_01", Source::File, Kind::Sound));
        let hash = joaat("horn_01") & SOUND_BITS;
        assert_eq!((short.get(hash | 5 << 29, Kind::Sound), short.get(joaat("horn_01"), Kind::Any)), (Some("horn_01"), None));
    }

    #[test]
    fn the_list_is_kept() {
        let folder = Folder::new();
        let path = Short::beside(&folder.0.join("names.txt"));
        let mut short = Short::load(&path).unwrap();
        assert!(short.is_empty());
        for (name, source, kind) in [("Mass", Source::Program, Kind::Field), ("horn", Source::MadeUp, Kind::Sound), ("two words", Source::File, Kind::Any)] { short.add(name, source, kind); }
        short.save(&path).unwrap();
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap() + "odd\tline\nfile\tany\t\n\n").unwrap();
        let again = Short::load(&path).unwrap();
        assert_eq!((again.counts(), again.get(joaat("mass"), Kind::Field), again.get(joaat("horn"), Kind::Sound)), ([1, 1, 1, 0], Some("Mass"), Some("horn")));
    }

    #[test]
    fn chance_is_told_apart() {
        // a billion names against 100,000 hashes give 23,000 hits by chance
        assert!(!is_no_chance(30_000, 1 << 30, 100_000, 1 << 32) && is_no_chance(300_000, 1 << 30, 100_000, 1 << 32));
        assert!(!is_no_chance(0, 0, 0, 1 << 32) && is_no_chance(1, 1000, 1000, 1 << 32));
    }
}
