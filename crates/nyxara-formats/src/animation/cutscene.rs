//! Cutscenes: who and what is in one, when its cameras change and whom one does not see, from the scene's file (`.zas`).
//!
//! The file of a scene is game data (`pso.rs`), with a table of all that is in it. A person has the 64-bit number of a
//! character there, a thing that of a model. The table has groups of sixteen places, and before them a byte for each, whose
//! highest bit says that nothing is there.
//!
//! What happens in a scene are events in lists. An event can have a list of its own, whose times count from its start. One
//! sort of event says who plays which clip and from which second of it, others when a camera films and whom one does not see.
//! These are in different lists, and further records of the table say which lists run together.

use nyxara_core::error::Result;
use nyxara_core::resource::value;
use nyxara_formats::pso::{Layout, Record};

/// The sorts of records in a scene's file.
mod class {
    pub const PERSON: u32 = 0x64D9_7283;
    /// Lists of events that run by the same clock.
    pub const TOGETHER: u32 = 0xC8D5_1B9E;
    /// Events: a clip plays, a camera is shown from here on, a camera moves, something is not seen.
    pub const PLAY: u32 = 0x0CB4_F193;
    pub const CUT: u32 = 0x275C_0161;
    pub const CAMERA_CLIP: u32 = 0x4591_B45B;
    pub const HIDE: u32 = 0xA550_10A3;
    pub const EVENTS: u32 = 0xEED7_E46F;
}

/// What these records have, by the hashes of the names.
mod member {
    /// Of a group of a table: the bytes, and the pairs with "Key" and "Item".
    pub const TAKEN: u32 = 0xB879_4C89;
    pub const PAIRS: u32 = 0x93C4_95AF;
    pub const KEY: u32 = 0x6098_A50E;
    pub const ITEM: u32 = 0x063F_A3F2;

    /// Of a person, and of most things that move.
    pub const CHARACTER: u32 = 0x8A94_4233;
    /// Of the other things: what says their model, and there "modelName".
    pub const SHAPE: u32 = 0xFBFA_718F;
    pub const MODEL: u32 = 0x0B93_9623;

    /// Of the scene: where it is, and there the matrix.
    pub const ORIGIN: u32 = 0xA176_F880;
    pub const MATRIX: u32 = 0x31E3_AD46;

    /// The keys of lists that run together.
    pub const LISTS: u32 = 0x379A_4935;
    /// Of a list: where everybody is at its start and at its end, by their keys, and there the two places.
    pub const PLACES: u32 = 0xEFEC_097E;
    pub const FIRST_PLACE: u32 = 0x904F_2ADF;
    pub const LAST_PLACE: u32 = 0xEA5F_AD61;

    /// Of an event: "startTime", "endTime", whether it is switched off, whom it is about, and there the key.
    pub const START: u32 = 0x929D_B78D;
    pub const END: u32 = 0x2B30_C60B;
    pub const OFF: u32 = 0xAB28_F89C;
    pub const WHO: u32 = 0x3950_39A9;
    pub const WHO_KEY: u32 = 0xC3C9_224B;
    pub const EVENTS: u32 = 0xDB01_2F3B;
    pub const OWN_EVENTS: u32 = 0x8809_5688;
    /// Of one that plays a clip: from which second of it, how fast, and which: its dictionary and its name.
    pub const FROM: u32 = 0x6B2E_466B;
    pub const RATE: u32 = 0x7E68_C088;
    pub const CLIP: u32 = 0xE71B_D32A;
    pub const DICTIONARY: u32 = 0x25DE_16DF;
    pub const NAME: u32 = 0x24FC_8F24;
}

/// Times that are closer than this are the same.
const NEAR: f32 = 0.002;

/// A camera films. All times are those of the scene's clips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub from: f32,
    pub to: f32,
    /// The number of the clip that moves the camera, and which second of it is shown first.
    pub camera: u32,
    pub at: f32,
}

#[derive(Debug, Default, PartialEq)]
pub struct Staging {
    /// The rows of the matrix that says where in the world the scene is; the last one is the place.
    pub origin: Option<[f32; 16]>,
    /// The numbers of clips, and the characters they move.
    pub people: Vec<(u32, u64)>,
    /// The numbers of clips, and the models they move.
    pub things: Vec<(u32, u64)>,
    /// In the order of time.
    pub shots: Vec<Shot>,
    /// Whom one does not see, by the number of the clip, from when to when.
    pub hidden: Vec<(u32, f32, f32)>,
    /// Where somebody is at a second of their clip. The clips move people of the usual size; the game makes them taller or
    /// smaller, and where they go with them. How much, one sees from this place and the one in the clip.
    pub stands: Vec<(u32, f32, [f32; 3])>,
}

/// An event, with the times of its list.
#[derive(Clone, Copy)]
struct Event {
    sort: u32,
    from: f32,
    to: f32,
    off: bool,
    who: u32,
    /// What plays, from which second of it, and how fast.
    dictionary: u32,
    clip: u32,
    at: f32,
    rate: f32,
    /// Where the scene says that it is, and when.
    stand: Option<(f32, [f32; 3])>,
}

impl Event {
    fn read(event: &Record, start: f32) -> Event {
        let number = |member: u32| event.get::<f32>(member).filter(|number| number.is_finite());
        let clip = event.inner(member::CLIP);
        let name = |member: u32| clip.and_then(|clip| clip.get::<u32>(member)).unwrap_or(0);
        Event {
            sort: event.class,
            from: start + number(member::START).unwrap_or(0.0),
            to: start + number(member::END).unwrap_or(0.0),
            off: event.get::<u8>(member::OFF).is_some_and(|off| off != 0),
            who: event.inner(member::WHO).and_then(|who| who.get(member::WHO_KEY)).unwrap_or(0),
            dictionary: name(member::DICTIONARY),
            clip: name(member::NAME),
            at: number(member::FROM).unwrap_or(0.0),
            rate: number(member::RATE).filter(|rate| *rate > 0.0).unwrap_or(1.0),
            stand: None,
        }
    }

    fn has(&self, time: f32) -> bool {
        self.from - NEAR <= time && time < self.to - NEAR
    }

    /// Which second of its clip is shown at a time of the list.
    fn second(&self, time: f32) -> f32 {
        self.at + (time - self.from) * self.rate
    }
}

/// The events of a list and of all lists in them, whose times count from `start`.
fn events(list: Record, start: f32, depth: u8, out: &mut Vec<Event>) {
    for record in list.list(member::EVENTS) {
        let event = Event::read(&record, start);
        out.push(event);
        if let Some(own) = record.linked(member::OWN_EVENTS).filter(|_| depth < 8) {
            events(Record { class: class::EVENTS, ..own }, event.from, depth + 1, out);
        }
    }
}

/// What a group of a table has, by its keys. Only some of a group's places are taken.
fn group<'l, 'a>(group: Record<'l, 'a>) -> Vec<(u32, Record<'l, 'a>)> {
    let Some(taken) = group.layout.place(group.class, member::TAKEN) else { return Vec::new() };
    let pairs = group.list(member::PAIRS).into_iter().enumerate();
    pairs.filter(|(place, _)| group.bytes.get(taken + place).is_some_and(|byte| *byte < 0x80)).filter_map(|(_, pair)| pair.get(member::KEY).zip(pair.linked(member::ITEM))).collect()
}

/// The table that a member of a record is: how many are in it, and where its groups begin.
fn table<'l, 'a>(record: &Record<'l, 'a>, member: u32) -> Vec<(u32, Record<'l, 'a>)> {
    let find = || {
        let layout = record.layout;
        let at = layout.place(record.class, member)?;
        let (class, groups) = layout.resolve(value(record.bytes, at + 8)?)?;
        let size = layout.size(class).filter(|size| *size > 0)?;
        let all = groups.chunks_exact(size).flat_map(|bytes| group(Record { layout, class, bytes }));
        Some(all.take(value::<u32>(record.bytes, at + 4)? as usize).collect())
    };
    find().unwrap_or_default()
}

/// Where a list says that somebody is, at its start or its end: whichever is farther from the middle of the scene.
fn stand(list: &Record, who: u32) -> Option<(f32, [f32; 3])> {
    let place = table(list, member::PLACES).into_iter().find(|entry| entry.0 == who)?.1;
    // at the very end the next piece of a clip has begun
    let ends = [(member::START, member::FIRST_PLACE, 0.0), (member::END, member::LAST_PLACE, 2.0 * NEAR)];
    let far = |spot: &[f32; 3]| spot.iter().map(|part| part * part).sum::<f32>();
    ends.into_iter()
        .filter_map(|(time, spot, before)| Some((place.get::<f32>(time)? - before, place.get::<[f32; 3]>(spot)?)))
        // where it is not known there is a number beyond any world
        .filter(|(time, spot)| time.is_finite() && spot.iter().all(|part| part.abs() < 1e5))
        .max_by(|a, b| far(&a.1).total_cmp(&far(&b.1)))
}

/// All that the tables of a scene's file have, by their keys.
fn entries<'l, 'a>(layout: &'l Layout<'a>) -> Vec<(u32, Record<'l, 'a>)> {
    layout.classes_with(&[member::TAKEN, member::PAIRS]).flat_map(|class| layout.all(class)).flat_map(group).collect()
}

/// Who and what is in a cutscene: `contents` is the scene's file, `first` the length of its first block, and `dictionary` the
/// number of the file its clips are in.
///
/// The scene plays its clips in stretches, some of which only come in some cases, and each has a clock of its own. The clips
/// have all of them one after the other. Where in them a stretch is, the events say that play them.
pub fn staging(contents: &[u8], first: usize, dictionary: u32) -> Result<Staging> {
    let layout = Layout::any(contents, first)?;
    let root = layout.root().map(|(class, bytes)| Record { layout: &layout, class, bytes });
    let origin = root.and_then(|root| root.inner(member::ORIGIN)?.get::<[f32; 16]>(member::MATRIX));
    let mut out = Staging { origin: origin.filter(|matrix| matrix.iter().all(|number| number.is_finite())), ..Staging::default() };

    let entries = entries(&layout);
    let mut lists: Vec<(u32, Vec<Event>)> = Vec::new();
    for (key, record) in entries.iter().copied().chain(root.map(|root| (0, root))) {
        let mut all = Vec::new();
        if let Some(list) = record.inner(member::EVENTS).filter(|list| list.class == class::EVENTS) { events(list, 0.0, 0, &mut all); }
        for play in all.iter_mut().filter(|event| event.sort == class::PLAY) { play.stand = stand(&record, play.who); }
        if !all.is_empty() { lists.push((key, all)); }
    }
    let mut together: Vec<Vec<u32>> = entries.iter().filter(|entry| entry.1.class == class::TOGETHER).map(|entry| entry.1.names(member::LISTS).collect()).collect();
    let alone: Vec<Vec<u32>> = lists.iter().map(|list| list.0).filter(|key| !together.iter().flatten().any(|other| other == key)).map(|key| vec![key]).collect();
    together.extend(alone);
    let mut stretches: Vec<Vec<Event>> = together.iter().map(|keys| lists.iter().filter(|list| keys.contains(&list.0)).flat_map(|list| list.1.iter().copied()).collect()).collect();
    // what is filmed says best what one sees
    let filmed = |stretch: &[Event]| stretch.iter().any(|event| [class::CUT, class::CAMERA_CLIP].contains(&event.sort));
    if stretches.iter().any(|stretch| filmed(stretch)) { stretches.retain(|stretch| filmed(stretch)); }

    let own = |event: &Event| event.sort == class::PLAY && !event.off && event.dictionary == dictionary;
    // a scene that says nothing of its clips has a single stretch, and that is all of them
    let silent = !stretches.iter().flatten().any(own);
    let mut players: Vec<(u32, u32)> = Vec::new();
    for stretch in &stretches {
        let of = |sort: u32| stretch.iter().filter(move |event| event.sort == sort);
        let plays: Vec<&Event> = stretch.iter().filter(|event| own(event)).collect();
        for play in plays.iter().filter(|play| play.clip != 0) {
            if !players.iter().any(|player| player.0 == play.clip) { players.push((play.clip, play.who)); }
            if let Some((time, spot)) = play.stand.filter(|stand| play.has(stand.0)) { out.stands.push((play.clip, play.second(time), spot)); }
        }
        // the cuts say it best; a stretch that has none still moves its cameras one after the other
        let sort = if of(class::CUT).any(|cut| !cut.off) { class::CUT } else { class::CAMERA_CLIP };
        for cut in of(sort).filter(|cut| cut.who != 0 && (sort == class::CAMERA_CLIP || !cut.off)) {
            let (from, rate) = match plays.iter().find(|play| play.has(cut.from)) {
                Some(play) => (play.second(cut.from), play.rate),
                None if silent => (cut.from, 1.0),
                None => continue,
            };
            let camera = of(class::CAMERA_CLIP).find(|camera| camera.who == cut.who && camera.has(cut.from));
            out.shots.push(Shot {
                from,
                to: from + (cut.to - cut.from) * rate,
                camera: camera.map(|camera| camera.clip).filter(|clip| *clip != 0).unwrap_or(cut.who),
                at: camera.map_or(0.0, |camera| camera.second(cut.from)),
            });
        }
        for hide in of(class::HIDE).filter(|hide| !hide.off && hide.who != 0) {
            for play in plays.iter().filter(|play| play.who == hide.who && play.clip != 0) {
                let (from, to) = (hide.from.max(play.from), hide.to.min(play.to));
                if to > from + NEAR { out.hidden.push((play.clip, play.second(from), play.second(to))); }
            }
        }
    }
    out.shots.sort_by(|a, b| a.from.total_cmp(&b.from));
    out.shots.dedup_by(|next, last| next.from < last.to - NEAR);
    out.hidden.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out.hidden.dedup_by(|next, last| {
        let more = next.0 == last.0 && next.1 <= last.2 + NEAR;
        if more { last.2 = last.2.max(next.2); }
        more
    });

    let far = |spot: &[f32; 3]| spot.iter().map(|part| part * part).sum::<f32>();
    out.stands.sort_by(|a, b| a.0.cmp(&b.0).then(far(&b.2).total_cmp(&far(&a.2))));
    out.stands.dedup_by_key(|stand| stand.0);

    // a clip that nothing plays may still have the name of somebody in the scene
    let named = entries.iter().map(|entry| entry.0).filter(|key| !players.iter().any(|player| player.0 == *key)).map(|key| (key, key)).collect::<Vec<_>>();
    for (clip, who) in players.into_iter().chain(named) {
        // other tables have the same keys, for where everybody is
        let shown = entries.iter().filter(|entry| entry.0 == who).find_map(|(_, record)| {
            let model = record.get::<u64>(member::CHARACTER).or_else(|| record.linked(member::SHAPE)?.get(member::MODEL));
            Some((record.class, model.filter(|model| *model != 0)?))
        });
        let Some((class, model)) = shown else { continue };
        if class == class::PERSON { out.people.push((clip, model)) } else { out.things.push((clip, model)) }
    }
    out.people.sort_unstable();
    out.people.dedup();
    out.things.sort_unstable();
    out.things.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use nyxara_formats::animation::cutscene::*;
    use nyxara_formats::pso::making::{item, Making, Put::{self, *}};

    const SCENE: u32 = 0xAAAA_0001;
    const GROUP: u32 = 0xAAAA_0002;
    const PAIR: u32 = 0xAAAA_0003;
    const SHAPE: u32 = 0xAAAA_0004;
    const PLACE: u32 = 0xAAAA_0005;
    const WHO: u32 = 0xAAAA_0006;
    const LIST: u32 = 0xAAAA_0007;
    const CLIP: u32 = 0xAAAA_0008;
    const THING: u32 = 0xAAAA_0009;
    const STAND: u32 = 0xAAAA_000A;
    const MOST: u32 = 8;
    /// The number of the scene's clip dictionary, and of another one.
    const OWN: u32 = 500;
    const OTHER: u32 = 501;

    /// The classes as in the game's files, with other places for the members and eight places in a group.
    fn classes() -> Making {
        let event = [(member::START, 0, 33, 0, 0), (member::END, 4, 33, 0, 0), (member::WHO, 8, 5, 0, WHO), (member::OFF, 12, 16, 0, 0), (member::OWN_EVENTS, 0x10, 7, 0, 0)];
        let play = [&event[..], &[(member::CLIP, 0x18, 5, 0, CLIP), (member::FROM, 0x20, 33, 0, 0), (member::RATE, 0x24, 33, 0, 0)]].concat();
        Making::default()
            .class(SCENE, 0x50, &[(member::ORIGIN, 0, 5, 0, PLACE)])
            .class(PLACE, 0x40, &[(member::MATRIX, 0, 65, 0, 0)])
            .class(GROUP, 0x10 + MOST * 0x10, &[(member::TAKEN, 0, 80, 1, MOST), item(16, 0), (member::PAIRS, 0x10, 80, 3, MOST), item(5, PAIR)])
            .class(PAIR, 0x10, &[(member::KEY, 0, 21, 0, 0), (member::ITEM, 8, 7, 0, 0)])
            .class(class::PERSON, 0x10, &[(member::CHARACTER, 0, 18, 0, 0)])
            .class(THING, 0x10, &[(member::SHAPE, 0, 7, 0, 0)])
            .class(SHAPE, 0x10, &[(member::MODEL, 0, 18, 0, 0)])
            .class(LIST, 0x20, &[(member::EVENTS, 0, 5, 0, class::EVENTS), (member::PLACES, 0x10, 7, 0, 0)])
            .class(STAND, 0x28, &[(member::START, 0, 33, 0, 0), (member::END, 4, 33, 0, 0), (member::FIRST_PLACE, 8, 51, 0, 0), (member::LAST_PLACE, 0x18, 51, 0, 0)])
            .class(class::TOGETHER, 0x10, &[(member::LISTS, 0, 92, 1, 0), item(21, 0)])
            .class(class::EVENTS, 0x10, &[(member::EVENTS, 0, 92, 1, 0), item(7, 0)])
            .class(class::CUT, 0x18, &event)
            .class(class::HIDE, 0x18, &event)
            .class(class::PLAY, 0x28, &play)
            .class(class::CAMERA_CLIP, 0x28, &play)
            .class(WHO, 4, &[(member::WHO_KEY, 0, 21, 0, 0)])
            .class(CLIP, 8, &[(member::DICTIONARY, 0, 21, 0, 0), (member::NAME, 4, 21, 0, 0)])
    }

    fn event(from: f32, to: f32, who: u32, off: u32, own: Put) -> Vec<Put> {
        vec![Float(from), Float(to), Word(who), Word(off), own]
    }

    fn play(from: f32, to: f32, who: u32, clip: [u32; 2], at: f32) -> Vec<Put> {
        [event(from, to, who, 0, none()), vec![Word(clip[0]), Word(clip[1]), Float(at), Float(1.0)]].concat()
    }

    fn none() -> Put {
        Raw(vec![0; 8])
    }

    #[test]
    fn a_scene_says_who_plays_and_when_the_cameras_change() {
        let long = |number: u64| Raw(number.to_le_bytes().to_vec());
        let stand = |first: [f32; 3], last: [f32; 3]| [vec![Float(0.0), Float(5.0)], [first, last].iter().flat_map(|spot| [spot[0], spot[1], spot[2], 0.0].map(Float)).collect()].concat();
        let matrix: Vec<Put> = (0..16).map(|number| Float(number as f32)).collect();
        let pair = |key: u32, block: u32| [Word(key), Word(0), Link(block, 0)];
        // the third place is free, whatever is in it
        let group = [vec![Raw(vec![1, 2, 0x80, 3, 4, 5, 6, 0x80]), Raw(vec![0; 8])], [pair(11, 3), pair(12, 4), pair(13, 3), pair(20, 6), pair(21, 7), pair(22, 8), pair(23, 9), pair(0, 3)].concat()].concat();
        let file = classes()
            .block(SCENE, &[matrix, vec![Raw(vec![0; 16])]].concat())
            .block(GROUP, &group)
            .block(class::PERSON, &[long(0xABCD), long(0)])
            .block(THING, &[Link(5, 0), long(0)])
            .block(SHAPE, &[long(0x1234), long(0)])
            // the list with the clips, the one with the cameras, one that never runs with them, and what says so
            .block(LIST, &[Word(3), Word(3), Link(10, 0), Word(2), Word(2), Link(22, 0)])
            .block(LIST, &[Word(3), Word(3), Link(11, 0), none(), none()])
            .block(LIST, &[Word(1), Word(1), Link(12, 0), none(), none()])
            .block(class::TOGETHER, &[Word(2), Word(2), Link(13, 0)])
            .block(class::EVENTS, &[Link(14, 0), Link(14, 0x28), Link(15, 0)])
            .block(class::EVENTS, &[Link(16, 0), Link(16, 0x18), Link(17, 0)])
            .block(class::EVENTS, &[Link(14, 0x50)])
            .block(WHO, &[Word(20), Word(21)])
            // the clips of the person are played from their tenth second on, the clip of the thing is called 99
            .block(class::PLAY, &[play(0.0, 5.0, 11, [OWN, 11], 10.0), play(0.0, 5.0, 12, [OWN, 99], 10.0), play(0.0, 5.0, 11, [OTHER, 98], 0.0)].concat())
            .block(class::HIDE, &event(1.0, 9.0, 12, 0, none()))
            // the second camera has an event of its own, whose time counts from there
            .block(class::CUT, &[event(0.0, 2.0, 14, 0, none()), event(2.0, 4.0, 15, 0, Link(18, 0))].concat())
            .block(class::CAMERA_CLIP, &play(1.0, 5.0, 15, [OWN, 97], 0.0))
            .block(class::EVENTS, &[Word(1), Word(1), Link(19, 0)])
            .block(class::EVENTS, &[Link(20, 0)])
            .block(class::CUT, &event(2.0, 3.0, 16, 0, none()))
            .block(WHO, &[Word(0), Word(0)])
            // one place is not known, and one is of nobody
            .block(GROUP, &[vec![Raw(vec![5, 0x80, 6, 0x80, 0x80, 0x80, 0x80, 0x80]), Raw(vec![0; 8])], [pair(11, 23), pair(12, 23), pair(12, 24)].concat(), vec![Raw(vec![0; 5 * 0x10])]].concat())
            .block(STAND, &stand([1.0, 2.0, 2.0], [3.0, 4.0, 0.0]))
            .block(STAND, &stand([1e10, 1e10, 1e10], [0.0, 1e10, 0.0]));
        let (contents, first) = file.resource(1);
        let staging = staging(&contents, first as usize, OWN).unwrap();
        assert_eq!(staging.origin.unwrap()[12..15], [12.0, 13.0, 14.0]);
        assert_eq!((&staging.people[..], &staging.things[..]), (&[(11, 0xABCD)][..], &[(12, 0x1234), (99, 0x1234)][..]));
        let shot = |from: f32, to: f32, camera: u32, at: f32| Shot { from, to, camera, at };
        assert_eq!(staging.shots, [shot(10.0, 12.0, 14, 0.0), shot(12.0, 14.0, 97, 1.0), shot(14.0, 15.0, 16, 0.0)]);
        assert_eq!(staging.hidden, [(99, 11.0, 15.0)]);
        // the end of the list is farther from the middle than its start
        assert_eq!(staging.stands, [(11, 10.0 + (5.0 - 2.0 * NEAR), [3.0, 4.0, 0.0])]);
        // where no clip of the scene is played, its cameras have the time of the clips
        let silent = self::staging(&contents, first as usize, 502).unwrap();
        assert_eq!((silent.shots[1], silent.hidden.len()), (shot(2.0, 4.0, 97, 1.0), 0));
        assert!(self::staging(&[0; 0x80], 0x80, OWN).is_err());
    }
}
