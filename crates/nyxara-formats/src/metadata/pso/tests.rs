use nyxara_core::hash::joaat;
use nyxara_formats::metadata::pso::*;
use nyxara_formats::metadata::pso::making::{item, Making, Put, Put::*};
use std::sync::Mutex;

const PAIR: u32 = 0xA001;
const TOP: u32 = 0xB002;
const COLOURS: u32 = 0xC003;

/// The first 5 members of the root are a number, a choice, a list of records, a map and a link; then a link to nothing,
/// a long list, a fixed one, and a member of an unknown kind.
fn sample() -> Making {
    let mut top = vec![Word(0xDEAD_BEEF), Word(2), Link(1, 0), Short(2), Short(2), Word(0)];
    top.extend([Raw(vec![1, 0, 0, 0, 0, 0, 0, 0]), Link(3, 0), Short(1), Short(1), Word(0), Link(4, 0), Link(0, 0)]);
    top.extend([Word(2), Word(2), Link(2, 0), Short(5), Short(6), Raw(vec![0xAB, 0xCD, 0xEF, 0x01])]);
    let members = [
        (0x61, 0, 21, 0, 0), (0x62, 4, 98, 0, COLOURS), (0x63, 8, kind::LIST, 9, 0), (0x64, 0x18, kind::MAP, 0, 0), (0x65, 0x30, kind::LINK, 0, 0),
        (0x66, 0x38, kind::LINK, 0, 0), (0x67, 0x40, kind::LONG_LIST, 10, 0), (0x68, 0x50, kind::FIXED, 11, 2), (0x69, 0x54, 66, 0, 0),
        item(kind::RECORD, PAIR), item(21, 0), item(19, 0),
    ];
    Making::default()
        .class(PAIR, 8, &[(0x51, 0, 21, 0, 0), (0x52, 4, 33, 0, 0)])
        .class(TOP, 0x58, &members)
        .choices(COLOURS, &[(1, joaat("red")), (2, joaat("blue"))])
        .block(PAIR, &[Word(7), Float(1.5), Word(9), Float(2.5)])
        .block(0x15, &[Word(10), Word(20)])
        .block(PAIR, &[Word(4), Float(2.5)])
        .block(PAIR, &[Word(8), Float(1.5)])
        .block(TOP, &top)
}

const SAMPLE: &str = "<_0x0000B002 type=\"_0x0000B002\" block=\"5\">
  <_0x00000061>3735928559</_0x00000061>
  <_0x00000062>blue</_0x00000062>
  <_0x00000063 n=\"2\">
    <Item type=\"_0x0000A001\">
      <_0x00000051>7</_0x00000051>
      <_0x00000052>1.5</_0x00000052>
    </Item>
    <Item type=\"_0x0000A001\">
      <_0x00000051>9</_0x00000051>
      <_0x00000052>2.5</_0x00000052>
    </Item>
  </_0x00000063>
  <_0x00000064 n=\"1\">
    <Item type=\"_0x0000A001\">
      <_0x00000051>4</_0x00000051>
      <_0x00000052>2.5</_0x00000052>
    </Item>
  </_0x00000064>
  <_0x00000065 type=\"_0x0000A001\">
    <_0x00000051>8</_0x00000051>
    <_0x00000052>1.5</_0x00000052>
  </_0x00000065>
  <_0x00000066 null=\"1\" />
  <_0x00000067 n=\"2\">
    <Item>10</Item>
    <Item>20</Item>
  </_0x00000067>
  <_0x00000068 n=\"2\">
    <Item>5</Item>
    <Item>6</Item>
  </_0x00000068>
  <_0x00000069 hex=\"1\">abcdef01</_0x00000069>
</_0x0000B002>
";

fn words(hash: u32) -> Option<String> {
    ["red", "blue"].into_iter().find(|word| joaat(word) == hash).map(String::from)
}

fn xml(bytes: &[u8], first: u64) -> String {
    let text = to_xml(bytes, first, &words).unwrap().unwrap();
    // without the line for XML itself and the note
    text.splitn(3, '\n').nth(2).unwrap().to_string()
}

fn forms(data: &Making, root: u32) -> [(Vec<u8>, u64); 3] {
    [(data.file(root), 0), data.resource(root), (data.older(root), 0)]
}

/// What `changed` makes of the file, read again. The file must be what the game takes for sound.
fn applied(bytes: &[u8], first: u64, changed: &str) -> Result<String> {
    let new = apply(bytes, first, changed)?;
    let mut sealed = grow::File { bytes: new.clone(), first: 0 };
    sealed.seal();
    assert!(sealed.bytes == new, "the checksum");
    Ok(xml(&new, if first == 0 { 0 } else { first + (new.len() - bytes.len()) as u64 }))
}

#[test]
fn every_form_reads_and_writes_the_same() {
    for (bytes, first) in forms(&sample(), 5) {
        assert_eq!(xml(&bytes, first), SAMPLE);
        assert!(apply(&bytes, first, SAMPLE).unwrap() == bytes);
        let changes = [("3735928559", "1"), ("blue", "red"), ("<Item>6<", "<Item>65535<"), ("abcdef01", "00112233"), ("<Item>10<", "<Item>11<")];
        let changed = changes.iter().fold(SAMPLE.to_string(), |text, (old, new)| text.replace(old, new));
        assert_eq!(applied(&bytes, first, &changed).unwrap(), changed);
        // 11 bytes of values, and the checksum's 4
        let new = apply(&bytes, first, &SAMPLE.replace("20", "21")).unwrap();
        let differ = bytes.iter().zip(&new).filter(|(old, new)| old != new).count();
        assert!(new.len() == bytes.len() && (1..=5).contains(&differ), "{differ}");
    }
}

#[test]
fn direct_reading() {
    let (bytes, first) = sample().resource(5);
    let layout = Layout::open(&bytes, first as usize).unwrap();
    let (class, top) = layout.root().unwrap();
    assert_eq!((class, top.len(), layout.size(PAIR), layout.place(TOP, 0x64), layout.place(TOP, 0x99)), (TOP, 0x58, Some(8), Some(0x18), None));
    assert!(layout.has(TOP, 8, kind::LIST) && !layout.has(TOP, 8, 21));
    let pairs = [7, 1.5f32.to_bits(), 9, 2.5f32.to_bits()].map(u32::to_le_bytes).concat();
    assert_eq!(layout.array(top, 8, 8), Some((PAIR, &pairs[..])));
    assert_eq!((layout.list(top, 8, 8), layout.list(top, 0x40, 4).len(), layout.list(top, 0x38, 4).len()), (&pairs[..], 8, 0));
    assert_eq!(layout.map(top, 0x18), Some((PAIR, 8, &[4, 2.5f32.to_bits()].map(u32::to_le_bytes).concat()[..])));
    assert_eq!((layout.records(PAIR).count(), layout.records(1).count()), (4, 0));
    assert_eq!(layout.resolve(1 | 8 << 20), Some((PAIR, &pairs[8..])));
    assert!(layout.resolve(1 | 16 << 20).is_none() && layout.resolve(9).is_none() && layout.array(top, 8, 9).is_none());
    assert!(Layout::open(&sample().file(5), 0).is_err());
}

#[test]
fn lists_get_longer_and_shorter() {
    let pair = |number: u32| format!("    <Item type=\"_0x0000A001\">\n      <_0x00000051>{number}</_0x00000051>\n      <_0x00000052>-3</_0x00000052>\n    </Item>\n");
    // an item in the middle of the long list, two at the end of the map
    let longer = SAMPLE
        .replace("7 n=\"2\">\n    <Item>10</Item>\n", "7 n=\"3\">\n    <Item>10</Item>\n    <Item>15</Item>\n")
        .replace("4 n=\"1\"", "4 n=\"3\"")
        .replace("  </_0x00000064>", &format!("{}{}  </_0x00000064>", pair(1), pair(2)));
    let shorter = SAMPLE.replace("<Item>10<", "<Item delete=\"1\">10<").replacen("<Item type", "<Item delete=\"1\" type", 1);
    let left = SAMPLE
        .replace("7 n=\"2\">\n    <Item>10</Item>\n", "7 n=\"1\">\n")
        .replace("3 n=\"2\"", "3 n=\"1\"")
        .replacen("    <Item type=\"_0x0000A001\">\n      <_0x00000051>7</_0x00000051>\n      <_0x00000052>1.5</_0x00000052>\n    </Item>\n", "", 1);
    for (bytes, first) in forms(&sample(), 5) {
        assert_eq!(applied(&bytes, first, &shorter).unwrap(), left);
        if bytes == sample().older(5) {
            assert!(format!("{:#}", applied(&bytes, first, &longer).unwrap_err()).contains("older form"));
        } else {
            assert_eq!(applied(&bytes, first, &longer).unwrap(), longer);
        }
    }
}

/// A list of links to records of the class that the list itself is in: its block moves with it.
#[test]
fn a_list_of_links_grows() {
    let members = [(0x71, 0, kind::LIST, 2, 0), (0x72, 0x10, 21, 0, 0), item(kind::LINK, 0)];
    let node = |number: u32, count: u16| [if count > 0 { Link(2, 0) } else { Link(0, 0) }, Short(count), Short(count), Word(0), Word(number), Word(0)];
    let data = Making::default().class(TOP, 0x18, &members).block(TOP, &[node(1, 1), node(2, 0)].concat()).block(0x7, &[Link(1, 0x18)]).block(0x15, &[Word(0)]);
    let leaf = |number: u32| format!("    <Item type=\"_0x0000B002\">\n      <_0x00000071 n=\"0\" />\n      <_0x00000072>{number}</_0x00000072>\n    </Item>\n");
    let whole = |leaves: &[u32]| format!("<_0x0000B002 type=\"_0x0000B002\" block=\"1\">\n  <_0x00000071 n=\"{}\">\n{}  </_0x00000071>\n  <_0x00000072>1</_0x00000072>\n</_0x0000B002>\n", leaves.len(), leaves.iter().map(|number| leaf(*number)).collect::<String>());
    for (bytes, first) in &forms(&data, 1)[..2] {
        assert_eq!(xml(bytes, *first), whole(&[2]));
        assert_eq!(applied(bytes, *first, &whole(&[5, 6, 7])).unwrap(), whole(&[5, 6, 7]));
        // an empty list has no item to copy, and an item with a list of its own cannot be copied
        let inner = whole(&[2]).replace("      <_0x00000071 n=\"0\" />\n", "      <_0x00000071 n=\"1\"><Item type=\"_0x0000B002\"/></_0x00000071>\n");
        assert!(format!("{:#}", applied(bytes, *first, &inner).unwrap_err()).contains("the list is empty in the file"));
    }
    let deep = Making::default().class(TOP, 0x18, &members).block(TOP, &[node(1, 1), [Link(2, 8), Short(1), Short(1), Word(0), Word(2), Word(0)], node(3, 0)].concat()).block(0x7, &[Link(1, 0x18), Link(1, 0x30)]);
    let bytes = deep.file(1);
    let text = xml(&bytes, 0);
    let (start, end) = (text.find("    <Item").unwrap(), text.rfind("  </_0x00000071>").unwrap());
    let error = apply(&bytes, 0, &format!("{}{}{}", &text[..end], &text[start..end], &text[end..])).unwrap_err();
    assert!(error.is::<Unlike>() && error.to_string().contains("cannot be copied yet"), "{error:#}");
}

#[test]
fn what_does_not_fit_is_refused() {
    let bytes = sample().file(5);
    let refused = |old: &str, new: &str| {
        let changed = SAMPLE.replacen(old, new, 1);
        assert_ne!(changed, SAMPLE);
        let error = apply(&bytes, 0, &changed).unwrap_err();
        (error.is::<Unlike>(), format!("{error:#}"))
    };
    for (old, new, says) in [
        ("_0x00000061>3735928559</_0x00000061>", "Other>1</Other>", "<Other> in line 2: the file has <_0x00000061> here"),
        (" block=\"5\"", "", "has no `block`"),
        ("block=\"5\"", "block=\"3\"", "the root of the file is block 5"),
        ("3 n=\"2\"", "3 n=\"3\"", "n is 3, but it has 2 items"),
        ("8 n=\"2\"", "8 n=\"2\"><Item>1</Item", "3 elements, and the file has 2"),
        ("    <Item>10</Item>\n", "", "has 1 items, and the file has 2"),
        ("Item type=\"_0x0000A001\"", "Item type=\"_0x0000A002\"", "in the file _0x0000A001"),
        ("null=\"1\" ", "", "a link cannot be made"),
        ("  <_0x00000066 null=\"1\" />\n", "", "has 8 elements, and the file has 9"),
    ] {
        let (unlike, error) = refused(old, new);
        assert!(unlike && error.contains(says), "{error}");
    }
    for (old, new, says) in [
        ("3735928559", "4294967296", "it can be from 0 to 4294967295"),
        ("3735928559", "a lot", "\"a lot\" is no whole number"),
        ("blue", "green", "\"green\" is none of the choices"),
        ("1.5", "1e39", "does not fit"),
        ("1.5", "1, 2", "has 2 numbers instead of 1"),
        ("abcdef01", "abcdef0", "not made of 8 hexadecimal digits"),
        ("<_0x00000061>", "<_0x00000061 delete=\"1\">", "only an item of a list can be deleted"),
        ("<Item>5<", "<Item delete=\"1\">5<", "a list of fixed length cannot lose items"),
        ("<Item>20</Item>", "<Item>20</Item><Item delete=\"1\">30</Item>", "this item is new"),
    ] {
        let (unlike, error) = refused(old, new);
        assert!(!unlike && error.contains(says), "{error}");
    }
    // the word for a hash is as good as the hash, whatever its case
    let named = Making::default().class(TOP, 4, &[(joaat("speed"), 0, 21, 0, 0)]).block(TOP, &[Word(5)]).file(1);
    let changed = xml(&named, 0).replace(&format!("_0x{:08X}", joaat("speed")), "Speed").replace(">5<", ">6<");
    assert!(applied(&named, 0, &changed).unwrap().contains(">6<"));
}

/// The same in all three forms: numbers as numbers, choices as words, and what is not known as bytes.
#[test]
fn json_for_other_programs() {
    let item = |a: u32, b: f64| serde_json::json!({ "$type": "0x0000A001", "0x00000051": a, "0x00000052": b });
    let right = serde_json::json!({
        "$type": "0x0000B002", "0x00000061": 0xDEAD_BEEFu32, "0x00000062": "blue", "0x00000063": [item(7, 1.5), item(9, 2.5)], "0x00000064": [item(4, 2.5)],
        "0x00000065": item(8, 1.5), "0x00000066": null, "0x00000067": [10, 20], "0x00000068": [5, 6], "0x00000069": { "$hex": "abcdef01" },
    });
    let (resource, first) = sample().resource(5);
    for (file, first) in [(sample().file(5), 0), (resource, first as usize)] {
        let made = to_json(&file, first, &|hash| words(hash)).unwrap().unwrap();
        assert_eq!((&made["root"], &made["choices"]["0x0000C003"]["blue"], made["blocks"].as_array().unwrap().len()), (&right, &2.into(), 5));
        let layout = Layout::any(&file, first).unwrap();
        let top = layout.all(TOP).next().unwrap();
        assert_eq!(top.json(&|hash| words(hash)).unwrap(), right);
        assert_eq!((top.pairs(0x64).len(), top.pairs(0x64)[0].get::<u32>(0x51), top.linked(0x65).and_then(|one| one.get::<u32>(0x51))), (1, Some(4), Some(8)));
        assert_eq!(top.list(0x63)[1].json(&no_words).unwrap(), item(9, 2.5));
        assert!(layout.all_with(&[0x51, 0x52]).count() == 4 && top.has(0x66) && !top.has(0x99));
    }
}

#[test]
fn texts_flags_and_long_names_in_json() {
    let members = [
        (joaat("text"), 0, kind::TEXT, 0, 0), (joaat("short"), 8, kind::SHORT_TEXT, 0, 0), (joaat("long"), 24, kind::SHORT_TEXT, 0, 0), (joaat("model"), 40, 8, 0, 0),
        (joaat("own"), 48, kind::OWN_NAME, 0, 0), (joaat("flags"), 52, 101, 40, COLOURS), (joaat("names"), 64, kind::LIST, 8, 0), (joaat("some"), 80, kind::PARTLY, 9, 3),
        item(kind::OWN_NAME, 0), item(21, 0),
    ];
    let mut short = b"abc".to_vec();
    short.resize(15, 0);
    short.push(0x83);
    let top = [Link(2, 0), Raw(short), Link(2, 4), Short(5), Short(6), Word(0), Raw(0x1122_3344_5566_7788u64.to_le_bytes().to_vec()), Word(joaat("red")), Word(0b110), Word(0b10), Word(0),
        Link(3, 0), Short(2), Short(2), Word(0), Word(5), Word(6), Word(7), Word(2)];
    let data = Making::default().class(TOP, 96, &members).choices(COLOURS, &[(1, joaat("red")), (33, joaat("blue"))]).block(TOP, &top).block(0x10, &[Raw(b"yes\0hello, more\0".to_vec())]).block(0x4D, &[Word(joaat("blue")), Word(0)]);
    let look = |hash: u32| ["text", "short", "long", "model", "own", "flags", "names", "some", "red", "blue"].into_iter().find(|word| joaat(word) == hash).map(str::to_string);
    let (file, first) = data.resource(1);
    for (file, first) in [(data.file(1), 0), (file, first as usize)] {
        let made = to_json(&file, first, &look).unwrap().unwrap()["root"].clone();
        let wanted = serde_json::json!({ "$type": "0x0000B002", "text": "yes", "short": "abc", "long": "hello", "model": "0x1122334455667788", "own": "red", "flags": ["red", 2, "blue"], "names": ["blue", null], "some": [5, 6] });
        assert_eq!(made, wanted);
    }
}

#[test]
fn plain_values() {
    use value::Shape;
    let known = |hash| words(hash);
    for (kind, bytes, text) in [
        (1, vec![1], "true"), (16, vec![0x80], "-128"), (17, vec![0x80], "128"), (18, vec![0xFE, 0xFF], "-2"), (19, vec![0xFE, 0xFF], "65534"),
        (22, vec![0xFF; 8], "-1"), (23, vec![0xFF; 8], "18446744073709551615"), (32, vec![0x66, 0x2E], "0.099975586"), (74, vec![0x78, 0x56, 0x34, 0x12], "0x12345678"),
        (75, joaat("red").to_le_bytes().to_vec(), "red"), (74, vec![0; 4], "0x00000000"), (96, vec![2], "blue"), (97, vec![0xFF, 0xFF], "-1"),
        (48, [1.0f32, -2.5].map(f32::to_le_bytes).concat(), "1, -2.5"), (50, [1.0f32, 2.0, 3.0].map(f32::to_le_bytes).concat(), "1, 2, 3"),
        (49, [1.0f32, 2.0, 3.0, 9.0].map(f32::to_le_bytes).concat(), "1, 2, 3"),
    ] {
        let shape = Shape::of(kind).unwrap();
        let choices = [(1, joaat("red")), (2, joaat("blue"))];
        assert_eq!((shape.bytes(), shape.show(&bytes, &choices, &known).as_str()), (bytes.len(), text));
        assert_eq!(shape.read(text, &bytes, &choices).unwrap(), bytes, "{text}");
    }
}

#[test]
fn damaged_files_are_refused() {
    let says = |bytes: &[u8], first: u64, text: &str| {
        let error = format!("{:#}", to_xml(bytes, first, &no_words).unwrap_err());
        assert!(error.contains(text), "{error}");
    };
    let far = Making::default().class(TOP, 4, &[(0x61, 0x1_0000, 21, 0, 0)]).block(TOP, &[Word(0)]);
    says(&far.file(1), 0, "the file ends in the middle of a value");
    // a million items without a size, and lists of lists that all lead to the same block
    let empty = Making::default().class(PAIR, 0, &[]).class(TOP, 16, &[(0x61, 0, kind::LONG_LIST, 1, 0), item(kind::RECORD, PAIR)]).block(TOP, &[Word(1_000_000), Word(1_000_000), Link(2, 0)]).block(PAIR, &[Word(0)]);
    says(&empty.file(1), 0, "hold more than the file does");
    let nested: Vec<Put> = (0..100).flat_map(|_| [Word(100), Word(100), Link(1, 0)]).collect();
    let nested = Making::default().class(TOP, 16, &[(0x61, 0, kind::LONG_LIST, 1, 0), item(kind::RECORD, TOP)]).block(TOP, &nested);
    says(&nested.file(1), 0, "nested too deep");
    let (bytes, first) = sample().resource(5);
    says(&bytes[..first as usize], first, "behind the end of the file");
    let mut many = bytes.clone();
    let choices = value::<u64>(&bytes, 0x30).unwrap() as usize - 0x5000_0000;
    many[choices + 16..choices + 20].fill(0xFF);
    says(&many, first, "more than this file can hold");
    // no form of it may bring the reader down
    for (bytes, first) in forms(&sample(), 5) {
        for at in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[at] ^= 0xFF;
            let _ = to_xml(&bad, first, &no_words);
            let _ = apply(&bad, first, SAMPLE);
            let _ = to_xml(&bytes[..at], first.min(at as u64), &no_words);
        }
    }
}

#[test]
fn a_document() {
    let mut top = Vec::new();
    for (block, count) in [(2, 4), (0, 0), (3, 1), (0, 0), (4, 3)] {
        top.extend([Word(count), Word(count), Link(block, 0)]);
    }
    let attribute = |name: &str, bits: u32, sort: u8| [Word(joaat(name)), Word(0), Word(bits), Byte(sort), Raw(vec![0; 3])];
    let element = |name: &str, child: u16, next: u16, first: u16, count: u8| [Word(joaat(name)), Short(0), Short(child), Short(next), Short(NONE), Short(first), Byte(count), Byte(0)];
    const NONE: u16 = 0xFFFF;
    let data = Making::default()
        .class(document::CLASS, 0x50, &[])
        .block(document::CLASS, &top)
        .block(1, &[attribute("id", 7, 3), attribute("at", 0, 1), attribute("on", 1, 4), attribute("size", 1.5f32.to_bits(), 2)].concat())
        .block(2, &[Float(1.0), Float(2.0), Float(-3.0)])
        .block(3, &[element("root", 1, NONE, 0, 1), element("first", NONE, 2, 1, 2), element("second", NONE, NONE, 3, 1)].concat());
    let words = |hash: u32| ["root", "first", "second", "id", "at", "on", "blue"].into_iter().find(|word| joaat(word) == hash).map(String::from);
    let bytes = data.file(1);
    assert!(to_xml(&bytes, 0, &words).unwrap().is_none());
    let size = format!("_0x{:08X}", joaat("size"));
    let wanted = format!("<?xml version=\"1.0\"?>\n<root id=\"7\">\n  <first at=\"1.000000, 2.000000, -3.000000\" on=\"true\" />\n  <second {size}=\"1.500000\" />\n</root>\n");
    assert_eq!(in_words(&bytes, &words).unwrap(), wanted);
    // elements that lead round in a circle end
    let mut circle = data.clone();
    circle.blocks[3].1[4] = Short(0);
    circle.blocks[3].1[12 - 4 + 2] = Short(0);
    assert!(in_words(&circle.file(1), &words).unwrap().len() < 1000);
    // without a root that leads to values there is the schema to show
    let schema = in_words(&sample().file(0), &words).unwrap();
    assert!(schema.contains("<struct name=\"0x0000A001\" size=\"8\">\n    <member name=\"0x00000051\" offset=\"0\" type=\"21\" />") && schema.contains("<value name=\"blue\" value=\"2\" />"), "{schema}");
}

/// Every so many files with game data (NYXARA_STEP) become XML, come back the same, and take a changed value.
#[test]
#[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
fn all_data_of_the_game() {
    use rayon::prelude::*;
    let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
    let step: usize = std::env::var("NYXARA_STEP").ok().and_then(|step| step.parse().ok()).unwrap_or(50);
    let counts = Mutex::new([0usize; 4]);
    let archives = ctx.archives(&folder).unwrap();
    let files = archives.iter().flat_map(|archive| archive.entries.iter().map(move |entry| (archive, entry)));
    let wanted = |ty: Option<u8>| matches!(ty, Some(11 | 73 | 74 | 87 | 93 | 94 | 108 | 111 | 113 | 115));
    let files: Vec<_> = files.filter(|(archive, entry)| wanted(entry.kind) && !archive.is_archive(entry)).step_by(step).collect();
    files.into_par_iter().with_max_len(8).for_each(|(archive, entry)| {
        let about = format!("{}/{}", archive.label, ctx.name(entry));
        let bytes = archive.read(&ctx.exe, entry).unwrap();
        let table = is_resource(&bytes) && nyxara_formats::texttable::entries(&bytes).is_ok_and(|texts| texts.is_some());
        if table || !(bytes.starts_with(b"PSIN") || is_resource(&bytes)) {
            return;
        }
        let Some(text) = to_xml(&bytes, entry.first, &no_words).unwrap_or_else(|error| panic!("{about}: {error:#}")) else {
            counts.lock().unwrap()[1] += 1;
            return;
        };
        assert!(apply(&bytes, entry.first, &text).unwrap() == bytes, "{about}");
        let mut found = [1, 0, 0, text.contains(" hex=") as usize];
        if let Some(at) = text.find(">1<") {
            let changed = format!("{}>2<{}", &text[..at], &text[at + 3..]);
            if let Ok(new) = apply(&bytes, entry.first, &changed) {
                assert!(to_xml(&new, entry.first, &no_words).unwrap().unwrap() == changed, "{about}");
                found[2] = 1;
            }
        }
        let mut counts = counts.lock().unwrap();
        counts.iter_mut().zip(found).for_each(|(count, more)| *count += more);
    });
    let [read, other, changed, partly] = counts.into_inner().unwrap();
    println!("{read} files read and written the same ({partly} with unknown bytes), {changed} changed; {other} without values");
    assert!(read > 0 && changed > 0);
}
