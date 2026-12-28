//! Finds the names behind the short hashes inside the game's files (`nyxara_core::short`). First it collects the hashes that
//! there are: of the fields and names in game data, the parameters of effects, the labels of texts and the sounds in banks.
//! Then it tries every word there is, from the best source to the worst: the game's program, the names of files, what
//! stands in files, names made up from those, and lists that somebody else made.

use nyxara_core::context::{Ctx, Steps};
use nyxara_core::error::{Context, Result};
use nyxara_core::hash::{joaat, joaat_exact};
use nyxara_core::names::{halves, numbers, readings, words, Pattern};
use nyxara_core::rpf::{Archive, Entry};
use nyxara_core::short::{is_no_chance, Kind, Short, Source, SOUND_BITS};
use nyxara_formats::{awc, fxdb, pso, texttable};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The hashes that names are looked for, each with what it is one of.
#[derive(Default)]
pub struct Wanted {
    pub plain: HashMap<u32, Kind>,
    pub sounds: HashSet<u32>,
}

impl Wanted {
    fn join(mut self, more: Wanted) -> Wanted {
        for (hash, kind) in more.plain { self.want(hash, kind); }
        self.sounds.extend(more.sounds);
        self
    }

    fn want(&mut self, hash: u32, kind: Kind) {
        if hash == 0 { return }
        let known = self.plain.entry(hash).or_insert(kind);
        if *known == Kind::Any { *known = kind; }
    }

    /// Adds what is in a file.
    pub fn look(&mut self, contents: &[u8], first: usize) {
        if contents.starts_with(b"ADAT") {
            self.sounds.extend(awc::hashes(contents).unwrap_or_default().into_iter().map(|hash| hash & SOUND_BITS));
        } else if fxdb::is_fxdb(contents) {
            fxdb::hashes(contents).unwrap_or_default().into_iter().for_each(|hash| self.want(hash, Kind::Param));
        } else if texttable::is_table(contents) || contents.starts_with(b"PSIN") {
            if let Ok(Some(texts)) = texttable::entries(contents) {
                texts.iter().for_each(|(label, _)| self.want(*label, Kind::Any));
            } else if let Ok(found) = pso::hashes(contents, first) {
                found.into_iter().for_each(|(hash, field)| self.want(hash, if field { Kind::Field } else { Kind::Any }));
            }
        }
    }

    /// Tries a name, and says for what it is one.
    fn fits(&self, name: &str) -> [Option<Kind>; 2] {
        let hash = joaat(name);
        let exact = || name.bytes().any(|letter| letter.is_ascii_uppercase()).then(|| self.plain.get(&joaat_exact(name)).copied())?;
        [self.plain.get(&hash).copied().or_else(exact), self.sounds.contains(&(hash & SOUND_BITS)).then_some(Kind::Sound)]
    }
}

type Hits = HashSet<(String, Kind)>;

/// The files whose contents say what is looked for, and those that have names as text.
fn sort(ctx: &Ctx, entry: &Entry, name: &str) -> [bool; 2] {
    match nyxara_core::kind::of(ctx.ending(entry), name) {
        Some("data" | "map" | "text" | "interface") => [true, true],
        Some("effect") => [true, true],
        Some("sound") => [true, false],
        Some("script") => [false, true],
        None => [true, true],
        _ => [false, false],
    }
}

fn each_file<T: Send>(ctx: &Ctx, archives: &[Archive], largest: u64, which: usize, empty: impl Fn() -> T + Sync + Send, look: impl Fn(&mut T, &[u8], &Entry) + Sync, join: impl Fn(T, T) -> T + Sync + Send) -> T {
    let fits = |entry: &&Entry| entry.size <= largest && entry.kind != Some(0) && sort(ctx, entry, ctx.names.get(entry.name).unwrap_or(""))[which];
    let files: Vec<_> = archives.iter().flat_map(|archive| archive.entries.iter().filter(fits).map(move |entry| (archive, entry))).collect();
    let steps = Steps::new(files.len());
    files.par_iter().fold(&empty, |mut all, (archive, entry)| {
        if let Ok(contents) = archive.read(&ctx.exe, entry) { look(&mut all, &contents, entry); }
        steps.next();
        all
    }).reduce(&empty, join)
}

/// What `make` makes of each item, tried against the hashes; and how many names that were.
fn try_all<T: Sync>(wanted: &Wanted, items: &[T], make: impl Fn(&T, &mut dyn FnMut(&str)) + Sync) -> (Hits, u64) {
    items.par_iter().fold(|| (Hits::new(), 0), |(mut hits, mut tried), item| {
        make(item, &mut |name| {
            tried += 1;
            wanted.fits(name).into_iter().flatten().for_each(|kind| { hits.insert((name.to_string(), kind)); });
        });
        (hits, tried)
    }).reduce(|| (Hits::new(), 0), |(mut hits, tried), more| { hits.extend(more.0); (hits, tried + more.1) })
}

/// Keeps made-up names of a kind if they are too many for chance.
fn keep(short: &mut Short, wanted: &Wanted, (hits, tried): (Hits, u64), what: &str) -> usize {
    let mut kept = 0;
    for sounds in [false, true] {
        let own: Vec<&(String, Kind)> = hits.iter().filter(|(_, kind)| (*kind == Kind::Sound) == sounds).collect();
        let (all, space) = if sounds { (wanted.sounds.len(), u64::from(SOUND_BITS) + 1) } else { (wanted.plain.len(), 1 << 32) };
        // what is known already is no proof for the others
        let new: Vec<_> = own.into_iter().filter(|(name, kind)| short.get(joaat(name), *kind).is_none()).collect();
        if !is_no_chance(new.len(), tried, all, space) { continue }
        kept += new.iter().filter(|(name, kind)| short.add(name, Source::MadeUp, *kind)).count();
    }
    eprintln!("{what}: {kept} new names");
    kept
}

/// Names made from others: their starts with other ends, and other numbers in them.
fn make_up(short: &mut Short, wanted: &Wanted, names: &HashSet<String>) {
    for sounds in [false, true] {
        let known: Vec<String> = short.all(sounds).map(str::to_ascii_lowercase).collect();
        let [starts, ends] = halves(known.iter().map(|name| &name[..]), 3);
        let found = try_all(wanted, &starts, |start, put| ends.iter().for_each(|end| put(&format!("{start}{end}"))));
        keep(short, wanted, found, "starts with other ends");
        let mut patterns: HashSet<Pattern> = HashSet::new();
        for name in known.iter().chain(names.iter().filter(|_| sounds)) {
            patterns.extend(numbers(name).last().filter(|place| place.len() <= 3).map(|place| Pattern::of(name, std::slice::from_ref(place))));
        }
        let patterns: Vec<Pattern> = patterns.into_iter().collect();
        let found = try_all(wanted, &patterns, |pattern, put| pattern.fill(&[0..100], put));
        keep(short, wanted, found, "other numbers");
    }
    // sounds are often called like a text or a file, with a number behind it
    let plain: Vec<&String> = names.iter().filter(|name| name.len() >= 6).collect();
    let found = try_all(wanted, &plain, |name, put| (1..=20).for_each(|number| put(&format!("{name}_{number:02}"))));
    keep(short, wanted, found, "names of files with a number");
}

pub struct Effort {
    pub largest: u64,
    pub make_up: bool,
    /// Lists that somebody else made, in any form: every word in them is tried.
    pub lists: Vec<PathBuf>,
}

pub fn build(ctx: &Ctx, folder: &Path, effort: &Effort) -> Result<()> {
    let list = ctx.names.path.as_deref().map(Short::beside).context("there is no folder for the list of names: --names can say where it goes")?;
    let archives = ctx.archives(folder)?;
    let wanted = each_file(ctx, &archives, effort.largest, 0, Wanted::default, |all, contents, entry| all.look(contents, entry.first as usize), Wanted::join);
    eprintln!("{} hashes of names and {} of sounds", wanted.plain.len(), wanted.sounds.len());
    let short = find(ctx, &wanted, effort, |take| {
        each_file(ctx, &archives, effort.largest, 1, Hits::new, |hits, contents, _| take(hits, contents), |mut all, more| { all.extend(more); all })
    })?;
    short.save(&list)?;
    let [program, file, made, other] = short.counts();
    let missing = wanted.plain.keys().filter(|hash| short.get(**hash, Kind::Any).is_none()).count() + wanted.sounds.iter().filter(|hash| short.get(**hash, Kind::Sound).is_none()).count();
    eprintln!("{} names in {}: {program} from the program, {file} from files, {made} made up, {other} from lists. {missing} hashes have none", short.len(), list.display());
    Ok(())
}

/// Tries all sources in turn. `in_files` gives the contents of files to what it is given.
fn find(ctx: &Ctx, wanted: &Wanted, effort: &Effort, in_files: impl FnOnce(&(dyn Fn(&mut Hits, &[u8]) + Sync)) -> Hits) -> Result<Short> {
    let mut short = Short::default();
    let add = |short: &mut Short, hits: Hits, source: Source| hits.into_iter().for_each(|(name, kind)| { short.add(&name, source, kind); });
    let look = |hits: &mut Hits, contents: &[u8]| {
        words(contents, |word| {
            let mut put = |name: &str| if name.len() < 128 { wanted.fits(name).into_iter().flatten().for_each(|kind| { hits.insert((name.to_string(), kind)); }) };
            // a name keeps its large letters where it is one as it stands
            word.split(|letter: char| " /\\:.=".contains(letter)).filter(|part| part.len() > 1).for_each(&mut put);
            readings(word, put);
        });
    };
    if ctx.program.is_file() {
        let mut hits = Hits::new();
        look(&mut hits, &std::fs::read(&ctx.program)?);
        add(&mut short, hits, Source::Program);
    }
    let files: HashSet<String> = ctx.names.all().flat_map(|name| [name.to_string(), name.rsplit('/').next().unwrap_or(name).to_string()]).collect();
    let list: Vec<&String> = files.iter().collect();
    add(&mut short, try_all(wanted, &list, |name, put| put(name)).0, Source::File);
    add(&mut short, in_files(&look), Source::File);
    if effort.make_up { make_up(&mut short, wanted, &files); }
    for path in &effort.lists {
        let mut hits = Hits::new();
        look(&mut hits, &std::fs::read(path).with_context(|| format!("reading {}", path.display()))?);
        // the last resort: only where nothing else has a name
        hits.retain(|(name, kind)| short.get(joaat(name), *kind).is_none());
        add(&mut short, hits, Source::List);
    }
    Ok(short)
}

#[cfg(test)]
mod tests {
    use nyxara_core::testing::{ctx, Folder};
    use nyxara_index::words::*;

    #[test]
    fn names_come_from_the_best_source() {
        let (mut ctx, folder) = (ctx(), Folder::new());
        ctx.names.add("levels/vehicles/picador");
        ctx.program = folder.file("game.exe", b"\0MaxSpeed\0nothing\0fSteeringLock\0");
        let list = folder.file("list.csv", b"0x1234,TopGear\n\"MaxSpeed\";\"engineTorque\"\n");
        let mut wanted = Wanted::default();
        for name in ["maxspeed", "picador", "health", "topgear", "enginetorque", "nobody"] { wanted.want(joaat(name), Kind::Field); }
        wanted.want(joaat_exact("fSteeringLock"), Kind::Field);
        wanted.sounds.insert(joaat("horn") & SOUND_BITS);
        let effort = Effort { largest: 0, make_up: false, lists: vec![list] };
        let short = find(&ctx, &wanted, &effort, |take| { let mut hits = Hits::new(); take(&mut hits, b"<Health>5</Health> a:/sfx/horn.wav <topGear/>"); hits }).unwrap();
        let got = |name: &str| (short.get(joaat(name), Kind::Field), short.source(joaat(name), Kind::Field));
        assert_eq!(got("maxspeed"), (Some("MaxSpeed"), Some(Source::Program)));
        assert_eq!(short.get(joaat_exact("fSteeringLock"), Kind::Field), Some("fSteeringLock"));
        assert_eq!(got("picador"), (Some("picador"), Some(Source::File)));
        assert!(got("health").0.is_some_and(|name| name.eq_ignore_ascii_case("health")) && got("topgear").1 == Some(Source::File));
        assert_eq!((got("enginetorque").1, got("nobody").0), (Some(Source::List), None));
        assert_eq!(short.get(joaat("horn"), Kind::Sound), Some("horn"));
    }

    #[test]
    fn made_up_names_need_more_than_chance() {
        let mut wanted = Wanted::default();
        let names: Vec<String> = (0..40).flat_map(|number| ["door", "horn", "engine", "tyre"].map(|part| format!("{part}_loop_{number:02}"))).collect();
        wanted.sounds.extend(names.iter().map(|name| joaat(name) & SOUND_BITS));
        let mut short = Short::default();
        for name in ["door_loop_01", "horn_loop_02", "engine_loop_03", "tyre_loop_04"] { short.add(name, Source::File, Kind::Sound); }
        make_up(&mut short, &wanted, &HashSet::new());
        assert!(names.iter().all(|name| short.get(joaat(name), Kind::Sound).is_some()));
        assert_eq!(short.source(joaat("tyre_loop_39"), Kind::Sound), Some(Source::MadeUp));
        // the same number of hits among a million names is nothing
        let hits: Hits = names.iter().map(|name| (format!("x{name}"), Kind::Sound)).collect();
        assert_eq!((keep(&mut short, &wanted, (hits.clone(), 1 << 28), "chance"), keep(&mut short, &wanted, (hits, 1000), "no chance")), (0, 160));
    }
}
