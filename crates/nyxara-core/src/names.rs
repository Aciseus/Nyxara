//! The names of the game's files. An archive has only their hashes, so Nyxara keeps a list of names, one
//! on each line, and finds a file's name by its hash. The list is made from the player's own copy of the
//! game: from the words in its files, and from what is made of known names and tried (`Pattern`).

use nyxara_core::error::{Context, Result};
use nyxara_core::hash::{joaat, joaat_exact, name64};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Names {
    known: HashMap<u64, String>,
    /// The file the list was read from.
    pub path: Option<PathBuf>,
}

impl Names {
    /// Nyxara's folder for data, where the list and the plugins are.
    pub fn data_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|folder| Path::new(&folder).join("Nyxara"))
    }

    /// The list to use if no other is named: the one in NYXARA_NAMES, or else `names.txt` in Nyxara's folder.
    pub fn default_path() -> Option<PathBuf> {
        let named = std::env::var_os("NYXARA_NAMES").map(PathBuf::from);
        named.or_else(|| Names::data_dir().map(|folder| folder.join("names.txt")))
    }

    /// Reads the list at `path`, which does not have to be there yet.
    pub fn load(path: Option<PathBuf>) -> Result<Names> {
        let text = match path.as_ref().map(std::fs::read_to_string) {
            Some(Err(error)) if error.kind() != ErrorKind::NotFound => return Err(error).with_context(|| format!("reading {}", path.unwrap_or_default().display())),
            Some(Ok(text)) => text,
            _ => String::new(),
        };
        let mut names = Names { path, ..Names::default() };
        text.lines().for_each(|line| { names.add(line.trim()); });
        Ok(names)
    }

    /// Writes the list to `path`, sorted.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut lines: Vec<&str> = self.all().collect();
        lines.sort_unstable();
        lines.push("");
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder.and_then(|_| std::fs::write(path, lines.join("\n"))).with_context(|| format!("writing {}", path.display()))
    }

    /// Adds a name. Returns whether it is new.
    pub fn add(&mut self, name: &str) -> bool {
        !name.is_empty() && self.known.insert(name64(name), name.to_ascii_lowercase()).is_none()
    }

    pub fn get(&self, hash: u64) -> Option<&str> {
        Some(self.known.get(&hash)?)
    }

    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.known.values().map(|name| &name[..])
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

/// Whether `name` is what `pattern` describes: `?` stands for any one letter, `*` for any number of them.
/// Large and small letters are the same.
pub fn fits(pattern: &str, name: &str) -> bool {
    fn same(piece: &[u8], text: &[u8]) -> bool {
        piece.len() == text.len() && piece.iter().zip(text).all(|(p, t)| *p == b'?' || p.eq_ignore_ascii_case(t))
    }
    let name = name.as_bytes();
    let mut pieces = pattern.as_bytes().split(|&letter| letter == b'*');
    let first = pieces.next().unwrap_or_default();
    let Some(last) = pieces.next_back() else { return same(first, name) };
    let Some(middle) = name.len().checked_sub(last.len()).filter(|&end| end >= first.len()) else { return false };
    let mut rest = &name[first.len()..middle];
    same(first, &name[..first.len()]) && same(last, &name[middle..]) && pieces.all(|piece| {
        let found = (0..=rest.len()).find(|&at| rest.get(at..at + piece.len()).is_some_and(|text| same(piece, text)));
        found.is_some_and(|at| { rest = &rest[at + piece.len()..]; true })
    })
}

/// Everything in `data` that could be a name or a path, in letters of one or of two bytes.
pub fn words(data: &[u8], mut found: impl FnMut(&str)) {
    let other = |letter: &u8| !letter.is_ascii_alphanumeric() && !b"_-./\\:@&+#%$ ".contains(letter);
    let mut look = |text: &[u8], least: usize| {
        for word in text.split(other).filter(|word| (least..256).contains(&word.len())) {
            found(std::str::from_utf8(word).unwrap_or_default());
        }
    };
    look(data, 2);
    let narrow: Vec<u8> = data.chunks_exact(2).map(|pair| if pair[1] == 0 { pair[0] } else { 0 }).collect();
    look(&narrow, 4);
}

/// The names that a word found in a file can mean. In a path that is all of it, what follows the drive, and
/// every end of it that starts after a slash; if there are spaces, also each part between them. All of
/// these also count without their ending.
pub fn readings(word: &str, mut found: impl FnMut(&str)) {
    let path = word.to_ascii_lowercase().replace('\\', "/");
    let path = path.trim_matches([' ', '.']).trim_start_matches('/');
    let inside = path.split_once(":/").map_or(path, |(_, rest)| rest.trim_start_matches('/'));
    let whole = [path, inside].into_iter().take(if path.len() == inside.len() { 1 } else { 2 });
    let ends = inside.match_indices('/').map(|(at, _)| &inside[at + 1..]);
    let parts = inside.split(' ').skip(if inside.contains(' ') { 0 } else { 1 });
    for reading in whole.chain(ends).chain(parts).filter(|reading| !reading.is_empty()) {
        found(reading);
        if let Some((stem, _)) = reading.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
            found(stem);
        }
    }
}

/// A name with places for numbers in it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pattern {
    /// the text around the numbers, one piece more than there are numbers
    text: Vec<String>,
    /// how many digits each number is filled up to with zeros
    digits: Vec<usize>,
}

impl Pattern {
    /// What this text stands for in a program that prints names with it: `%d`, or `%03d` for three digits.
    /// None if it has other things to fill in, or not one or two numbers.
    pub fn printed(format: &str) -> Option<Pattern> {
        let mut pattern = Pattern { text: vec![String::new()], digits: Vec::new() };
        let mut pieces = format.split('%');
        pattern.text[0].push_str(pieces.next()?);
        while let Some(piece) = pieces.next() {
            let after = piece.trim_start_matches(|letter: char| letter.is_ascii_digit());
            if piece.is_empty() {
                // %% prints one
                let literal = pieces.next()?;
                pattern.text.last_mut()?.extend(["%", literal]);
            } else {
                let rest = after.strip_prefix(['d', 'i', 'u'])?;
                pattern.digits.push(match piece[..piece.len() - after.len()].trim_start_matches('0') {
                    "" => 0,
                    width => width.parse().ok().filter(|&width| width <= 8)?,
                });
                pattern.text.push(rest.to_string());
            }
        }
        (1..=2).contains(&pattern.digits.len()).then_some(pattern)
    }

    /// `name` with its numbers at `places` taken out. One that starts with a zero has a fixed length.
    pub fn of(name: &str, places: &[Range<usize>]) -> Pattern {
        let starts = std::iter::once(0).chain(places.iter().map(|place| place.end));
        let ends = places.iter().map(|place| place.start).chain([name.len()]);
        Pattern {
            text: starts.zip(ends).map(|(start, end)| name[start..end].to_string()).collect(),
            digits: places.iter().map(|place| if place.len() > 1 && name[place.clone()].starts_with('0') { place.len() } else { 0 }).collect(),
        }
    }

    /// Every name with numbers from these ranges, one for each place.
    pub fn fill(&self, ranges: &[Range<u64>], found: &mut dyn FnMut(&str)) {
        fn next(pattern: &Pattern, place: usize, ranges: &[Range<u64>], name: &mut String, found: &mut dyn FnMut(&str)) {
            let start = name.len();
            name.push_str(&pattern.text[place]);
            match ranges.get(place) {
                None => found(name),
                Some(range) => {
                    let before = name.len();
                    for number in range.clone() {
                        use std::fmt::Write;
                        let _ = write!(name, "{number:0digits$}", digits = pattern.digits[place]);
                        next(pattern, place + 1, ranges, name, found);
                        name.truncate(before);
                    }
                }
            }
            name.truncate(start);
        }
        next(self, 0, ranges, &mut String::new(), found);
    }

    /// Every name that a program can print with this: with numbers below 10,000, or 1,000 if there are two.
    pub fn fill_all(&self, found: &mut dyn FnMut(&str)) {
        let most = if self.digits.len() == 1 { 10_000 } else { 1000 };
        self.fill(&vec![0..most; self.digits.len()], found);
    }

    /// The name with any other number in its only place, up to 99,999.
    pub fn count_up(&self, found: &mut dyn FnMut(&str)) {
        let most = match self.digits[0] { 0 => 100_000, digits => 10u64.pow(digits.min(5) as u32) };
        self.fill(&[0..most], found);
    }
}

/// Where the numbers in `name` are.
pub fn numbers(name: &str) -> Vec<Range<usize>> {
    let digit = |at: usize| name.as_bytes().get(at).is_some_and(u8::is_ascii_digit);
    let starts = (0..name.len()).filter(|&at| digit(at) && (at == 0 || !digit(at - 1)));
    starts.map(|start| start..(start..).find(|&at| !digit(at)).unwrap()).collect()
}

/// The numbers to try in the place of the one at `place`: all of the same length, or if it has more than
/// three digits, those around it. At most `most`.
pub fn near(name: &str, place: Range<usize>, most: u64) -> Range<u64> {
    let all = if place.len() <= 3 {
        0..10u64.pow(place.len() as u32)
    } else {
        let number = name[place].parse().unwrap_or(0u64);
        number.saturating_sub(1000)..number.saturating_add(1000)
    };
    all.start..all.end.min(all.start + most)
}

/// The beginnings and the ends of these names, cut where a `_`, `/` or `@` starts the end. Only those that
/// at least `least` names have.
pub fn halves<'a>(names: impl Iterator<Item = &'a str>, least: usize) -> [Vec<String>; 2] {
    let mut count: [HashMap<&str, usize>; 2] = Default::default();
    for name in names {
        for at in name.match_indices(['_', '/', '@']).map(|(at, _)| at).filter(|&at| at > 0) {
            let (beginning, end) = name.split_at(at);
            *count[0].entry(beginning).or_default() += 1;
            *count[1].entry(end).or_default() += 1;
        }
    }
    count.map(|count| count.into_iter().filter(|(_, times)| *times >= least).map(|(half, _)| half.to_string()).collect())
}

/// What names have around other names, as in `clothsim_<model>_cloth001`: the text before and after. Each
/// name counts for the longest name inside it. The `most` that are there most often, but at least twice.
pub fn frames<'a>(names: &[&'a str], most: usize) -> Vec<(&'a str, &'a str)> {
    let known: HashSet<&str> = names.iter().copied().collect();
    let mut count: HashMap<(&str, &str), usize> = HashMap::new();
    for name in names {
        let cuts: Vec<usize> = name.match_indices(['_', '@', '+', '-']).map(|(at, _)| at).collect();
        let starts = std::iter::once(0).chain(cuts.iter().map(|at| at + 1));
        let ends = cuts.iter().copied().chain([name.len()]);
        let mut inner: Vec<(usize, usize)> = starts.flat_map(|start| ends.clone().map(move |end| (start, end))).collect();
        inner.retain(|&(start, end)| end >= start + 4 && end - start < name.len());
        inner.sort_by_key(|&(start, end)| (Reverse(end - start), start));
        if let Some((start, end)) = inner.into_iter().find(|&(start, end)| known.contains(&name[start..end])) {
            *count.entry((&name[..start], &name[end..])).or_default() += 1;
        }
    }
    let mut frames: Vec<_> = count.into_iter().filter(|(_, times)| *times > 1).collect();
    frames.sort_unstable_by_key(|(frame, times)| (Reverse(*times), *frame));
    frames.into_iter().take(most).map(|(frame, _)| frame).collect()
}

/// The words in the game's program by their hashes. The names in game data and models have such hashes: most as if all letters were
/// small, but those of the members of game data and their choices as they are written.
pub fn program_words(program: &Path) -> Result<HashMap<u32, String>> {
    let contents = std::fs::read(program).with_context(|| format!("reading {}", program.display()))?;
    let mut known = HashMap::new();
    words(&contents, |word| {
        if word.len() < 64 && !word.contains(' ') {
            known.entry(joaat(word)).or_insert_with(|| word.to_string());
            if word.bytes().any(|letter| letter.is_ascii_uppercase()) { known.entry(joaat_exact(word)).or_insert_with(|| word.to_string()); }
        }
    });
    Ok(known)
}

#[cfg(test)]
mod tests {
    use nyxara_core::names::*;

    fn all(mut make: impl FnMut(&mut dyn FnMut(&str))) -> Vec<String> {
        let mut found = Vec::new();
        make(&mut |name| found.push(name.to_string()));
        found
    }

    #[test]
    fn patterns_for_searching() {
        for (pattern, name) in [("*.zdr", "Wheel.ZDR"), ("a?c", "abc"), ("*", ""), ("a*b*c", "a-b-b-c"), ("*ab*", "aab"), ("ab*b", "abb"), ("**", "x")] {
            assert!(fits(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [("*.zdr", "wheel.zft"), ("a?c", "ac"), ("", "a"), ("ab*b", "ab"), ("a*b*c", "acb"), ("?", "")] {
            assert!(!fits(pattern, name), "{pattern} {name}");
        }
    }

    #[test]
    fn words_in_a_file() {
        let data = [b"\x01data/a.xml\0x\0ok\xFF".to_vec(), "wide".encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(), b"\xFF".to_vec()].concat();
        // the wide word starts at an even place only if what stands before it is even
        let found = all(|put| words(&data, put));
        assert_eq!(found[..2], ["data/a.xml", "ok"]);
        assert_eq!(all(|put| words(&"wide".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>(), put)), ["wide"]);
        assert_eq!(all(|put| readings("Platform:/Levels\\Map.rpf", put)), ["platform:/levels/map.rpf", "platform:/levels/map", "levels/map.rpf", "levels/map", "map.rpf", "map"]);
        assert_eq!(all(|put| readings(" one two. ", put)), ["one two", "one", "two"]);
        assert!(all(|put| readings("...", put)).is_empty());
    }

    #[test]
    fn numbers_in_names() {
        assert_eq!(numbers("a01_b7"), [1..3, 5..6]);
        let first = Pattern::of("a01_b7", &[1..3]);
        assert_eq!(first, Pattern::of("a09_b7", &[1..3]));
        assert_ne!(first, Pattern::of("a11_b7", &[1..3]));
        assert_eq!(all(|put| first.fill(&[8..11], put)), ["a08_b7", "a09_b7", "a10_b7"]);
        let both = Pattern::of("a01_b7", &[1..3, 5..6]);
        assert_eq!(all(|put| both.fill(&[0..2, 3..5], put)), ["a00_b3", "a00_b4", "a01_b3", "a01_b4"]);
        assert_eq!((near("x25", 1..3, 1000), near("x5000", 1..5, 1000), near("x5000", 1..5, 10_000)), (0..100, 4000..5000, 4000..6000));
        assert_eq!((all(|put| first.count_up(put)).len(), all(|put| Pattern::of("a5", &[1..2]).count_up(put)).len()), (100, 100_000));
    }

    #[test]
    fn what_programs_print() {
        let cell = Pattern::printed("navmesh[%d][%02d]").unwrap();
        assert_eq!(all(|put| cell.fill(&[7..8, 3..4], put)), ["navmesh[7][03]"]);
        let percent = Pattern::printed("%u%%_a%%b").unwrap();
        assert_eq!(all(|put| percent.fill(&[5..6], put)), ["5%_a%b"]);
        assert_eq!(all(|put| percent.fill_all(put)).len(), 10_000);
        for other in ["plain", "%s_%d", "%d%d%d", "%", "%.2f", "%12d", "a%"] {
            assert_eq!(Pattern::printed(other), None, "{other}");
        }
    }

    #[test]
    fn parts_of_names() {
        let [mut starts, ends] = halves(["n07_w13_a", "n07_w13_b", "n07@x"].into_iter(), 2);
        starts.sort_unstable();
        assert_eq!((starts, ends), (vec!["n07".to_string(), "n07_w13".into()], vec![]));
        let names = ["car_one", "cloth_car_one_01", "cloth_boat_01", "boat", "lod_boat", "boa"];
        assert_eq!(frames(&names, 5), [("cloth_", "_01")]);
    }

    #[test]
    fn lists_are_kept() {
        let path = std::env::temp_dir().join(format!("nyxara-names-{}", std::process::id())).join("names.txt");
        let mut names = Names::load(Some(path.clone())).unwrap();
        assert!(names.is_empty() && names.add("B/Two") && names.add("a") && !names.add("b/two") && !names.add(""));
        names.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\nb/two\n");
        let again = Names::load(Some(path.clone())).unwrap();
        assert_eq!((again.len(), again.get(name64("B/two"))), (2, Some("b/two")));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
