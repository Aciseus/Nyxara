//! The game's films (`.bk2`, Bink 2). Archives hold them as they are, so a saved copy plays in any program that knows
//! Bink. What a film is stands at its start: its size, length and speed, its sound tracks, and where each picture is.
//! The pictures themselves are not decoded.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::value;

/// Enough of a film to read what it is: its start with the places of the pictures.
pub const START: usize = 1 << 20;
/// The largest table of pictures that is read, for two hours at 60 pictures a second.
const MOST_PICTURES: u32 = 432_000;
/// Films in an archive start at multiples of this.
const STEP: usize = 4096;
const STEREO: u16 = 0x2000;

#[derive(Debug, PartialEq)]
pub struct Track {
    pub number: u32,
    /// Samples a second.
    pub rate: u16,
    pub stereo: bool,
}

#[derive(Debug, PartialEq)]
pub struct Film {
    /// `KB2` and the letter of its version.
    pub sort: String,
    pub width: u32,
    pub height: u32,
    pub pictures: u32,
    /// Pictures that can be shown without the ones before them.
    pub whole_pictures: usize,
    /// Pictures a second, as a fraction.
    pub speed: [u32; 2],
    pub tracks: Vec<Track>,
    /// The file is as long as its start says, and its pictures follow each other up to its end.
    pub complete: bool,
}

impl Film {
    pub fn is_one(contents: &[u8]) -> bool {
        contents.starts_with(b"KB2") || contents.starts_with(b"BIK")
    }

    /// `start` is the start of the film or all of it, `size` how long the whole is.
    pub fn read(start: &[u8], size: u64) -> Result<Film> {
        ensure!(Film::is_one(start), "this is not a Bink film");
        let number = |at: usize| value::<u32>(start, at).context("the film ends in its first lines");
        let [pictures, width, height, speed, unit, tracks] = [8, 20, 24, 28, 32, 40].map(number);
        let (pictures, tracks) = (pictures?, tracks? as usize);
        ensure!((1..=MOST_PICTURES).contains(&pictures) && tracks <= 256, "the film has {pictures} pictures and {tracks} sound tracks, which makes no sense");
        // since version i of Bink 2 there is one more number before the tracks
        let list = if start[0] == b'K' && start[3] >= b'i' { 48 } else { 44 };
        let read = |track: usize| {
            let about = number(list + 4 * (tracks + track))?;
            Ok(Track { number: number(list + 4 * (2 * tracks + track))?, rate: about as u16, stereo: (about >> 16) as u16 & STEREO != 0 })
        };
        // each number is the place of a picture, odd if the picture is a whole one. The last is the end of the film
        let table: Vec<u32> = (0..=pictures as usize).map_while(|picture| value(start, list + 12 * tracks + 4 * picture)).collect();
        let place = |picture: &u32| picture & !1;
        let whole = table.len() == pictures as usize + 1;
        let in_order = table.windows(2).all(|two| place(&two[0]) < place(&two[1]));
        Ok(Film {
            sort: String::from_utf8_lossy(&start[..4]).into_owned(),
            width: width?,
            height: height?,
            pictures,
            whole_pictures: table.iter().take(pictures as usize).filter(|&picture| picture & 1 == 1).count(),
            speed: [speed?, unit?.max(1)],
            tracks: (0..tracks).map(read).collect::<Result<_>>()?,
            complete: whole && in_order && u64::from(number(4)?) + 8 == size && table.last().is_some_and(|end| u64::from(place(end)) == size),
        })
    }

    /// Whether these bytes are the start of a film for certain, and how long it is. In an archive without a table of contents
    /// nothing else says where a film is, so everything has to fit: the first picture is a whole one behind the table, and
    /// none is larger than the header says or ends behind the film.
    pub fn sure(start: &[u8]) -> Option<u64> {
        let number = |at: usize| value::<u32>(start, at);
        let size = u64::from(number(4)?) + 8;
        let film = Film::read(start, size).ok().filter(|film| (16..=16_384).contains(&film.width) && (16..=16_384).contains(&film.height) && film.speed[0] > 0)?;
        let largest = number(12)?;
        let table = if start[0] == b'K' && start[3] >= b'i' { 48 } else { 44 } + 12 * film.tracks.len();
        let places: Vec<u32> = (0..=film.pictures as usize).map_while(|picture| number(table + 4 * picture)).collect();
        let first_fits = places.first().is_some_and(|first| first & 1 == 1 && (first & !1) as usize >= table + 4 * (film.pictures as usize + 1));
        let sizes_fit = places.windows(2).all(|two| (two[0] & !1) < (two[1] & !1) && (two[1] & !1) - (two[0] & !1) <= largest && u64::from(two[1] & !1) <= size);
        (first_fits && sizes_fit && (places.len() <= film.pictures as usize || film.complete)).then_some(size)
    }

    /// All films in the bytes of an archive: where each starts, and how long it is. They lie at multiples of 4096.
    pub fn scan(archive: &[u8]) -> Vec<(usize, usize)> {
        let (mut found, mut at) = (Vec::new(), 0);
        while at < archive.len() {
            let start = &archive[at..archive.len().min(at + START)];
            let length = if Film::is_one(start) { Film::sure(start).map(|length| length as usize) } else { None };
            at = match length {
                Some(length) => {
                    // one at the end can be cut off, and is still worth having
                    found.push((at, length.min(archive.len() - at)));
                    (at + length).next_multiple_of(STEP)
                }
                None => at + STEP,
            };
        }
        found
    }

    pub fn seconds(&self) -> f64 {
        if self.speed[0] == 0 { 0.0 } else { f64::from(self.pictures) * f64::from(self.speed[1]) / f64::from(self.speed[0]) }
    }

    pub fn as_json(&self) -> serde_json::Value {
        let tracks: Vec<_> = self.tracks.iter().map(|track| serde_json::json!({ "number": track.number, "rate": track.rate, "channels": 1 + u8::from(track.stereo) })).collect();
        serde_json::json!({
            "sort": self.sort, "width": self.width, "height": self.height, "frames": self.pictures, "keyframes": self.whole_pictures,
            "fps": f64::from(self.speed[0]) / f64::from(self.speed[1]), "seconds": self.seconds(), "tracks": tracks, "complete": self.complete,
        })
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::video::bink::*;

    /// A film with two pictures, the first a whole one.
    fn film(sort: &[u8; 4], tracks: &[(u16, u16, u32)]) -> Vec<u8> {
        let extra = usize::from(sort[3] >= b'i');
        let list = 44 + 4 * extra + 12 * tracks.len();
        let (first, second, end) = (list + 12, list + 32, list + 40);
        let mut file: Vec<u8> = sort.to_vec();
        for number in [end - 8, 2, 20, 2, 1280, 720, 30, 1, 0, tracks.len()] {
            file.extend((number as u32).to_le_bytes());
        }
        file.resize(44 + 4 * extra + 4 * tracks.len(), 7);
        file.extend(tracks.iter().flat_map(|&(rate, flags, _)| [rate.to_le_bytes(), flags.to_le_bytes()].concat()));
        file.extend(tracks.iter().flat_map(|track| track.2.to_le_bytes()));
        for place in [first | 1, second, end] {
            file.extend((place as u32).to_le_bytes());
        }
        file.resize(end, 9);
        file
    }

    #[test]
    fn the_start_says_what_a_film_is() {
        for sort in [b"KB2n", b"KB2g", b"BIKi"] {
            let contents = film(if sort == b"BIKi" { b"KB2h" } else { sort }, &[(48_000, 0x7000, 0), (44_100, 0x1000, 3)]);
            let film = Film::read(&contents, contents.len() as u64).unwrap();
            assert_eq!((film.width, film.height, film.pictures, film.whole_pictures, film.speed), (1280, 720, 2, 1, [30, 1]));
            assert_eq!(film.tracks, [Track { number: 0, rate: 48_000, stereo: true }, Track { number: 3, rate: 44_100, stereo: false }]);
            assert!(film.complete && (film.seconds() - 2.0 / 30.0).abs() < 1e-9);
            assert!(!Film::read(&contents, contents.len() as u64 + 1).unwrap().complete);
        }
    }

    #[test]
    fn films_in_an_archive() {
        let one = film(b"KB2n", &[(48_000, 0x7000, 0)]);
        let mut archive = vec![7; 3 * STEP];
        for at in [STEP, 3 * STEP, 5 * STEP + 16] {
            archive.resize(at, 7);
            archive.extend(&one);
        }
        // the last one does not lie where one can, and this one says that it has larger pictures than it may
        archive.resize(6 * STEP, 7);
        archive.extend(&one);
        archive[6 * STEP + 12] = 4;
        assert_eq!(Film::scan(&archive), [(STEP, one.len()), (3 * STEP, one.len())]);
        assert!(Film::sure(&one).is_some() && Film::scan(b"KB2n").is_empty());
    }

    #[test]
    fn a_broken_film_is_an_error_and_no_panic() {
        let contents = film(b"KB2n", &[(48_000, 0x7000, 0)]);
        for cut in 0..contents.len() {
            if let Ok(film) = Film::read(&contents[..cut], cut as u64) {
                assert!(!film.complete, "{cut}");
            }
        }
        assert!(Film::read(b"RIFF", 4).is_err());
        let mut many = contents;
        many[8..12].fill(0xFF);
        assert!(Film::read(&many, many.len() as u64).is_err());
    }
}
