//! The effects of the game (`.fxdb`) as JSON: which shaders they use in what order, and what these take.
//!
//! The file has a stamp, then groups and parameters that all effects share, six lists of shaders, one for each stage,
//! and the effects. A shader is a packed DXBC container; one of its parts, `PSV0`, says what it takes. An effect has for
//! each stage the numbers of its shaders. Its passes choose from these, and its techniques are rows of passes.
//!
//! Parameters are a table: how many things a shader can take and how many variables, then 24 bytes for each. A block of
//! constants says where its variables are in the table. The names are hashes, but for samplers.

use flate2::read::DeflateDecoder;
use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{value, values, Cursor};
use nyxara_formats::pso::Words;
use rayon::prelude::*;
use serde_json::{json, Value};
use std::io::Read;

/// Vertex, pixel, geometry and compute shaders. What the two between are for is not known.
const STAGES: [&str; 6] = ["VS", "PS", "GS", "S3", "S4", "CS"];

/// The bytes of a shader's hash and of what else is known about it, which is not read.
const ABOUT_SHADER: usize = 8 + 0x90;
/// The same for an effect.
const ABOUT_EFFECT: usize = 0x48 + 8;
/// The bytes of an effect's settings, of which there are four lists.
const SETTINGS: [usize; 4] = [16, 24, 68, 36];
/// In place of a length: the group is one of the shared ones.
const SHARED: u32 = 0x8000_0000;

const RECORD: usize = 24;
const SAMPLER: u8 = 0x23;
const CONSTANTS: u8 = 0x30;

pub fn is_fxdb(contents: &[u8]) -> bool {
    contents.starts_with(b"SGD5") || contents.starts_with(b"SGD4")
}

/// The text up to the first zero.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or(bytes)).into_owned()
}

/// Bytes with their length before them.
fn block<'a>(file: &mut Cursor<'a>) -> Result<&'a [u8]> {
    let length = file.get::<u32>()?;
    file.take(length as usize)
}

fn numbers(file: &mut Cursor) -> Result<Vec<u32>> {
    let count = file.get::<u32>()?;
    file.list(count as usize)
}

fn name(file: &mut Cursor) -> Result<String> {
    let length = file.get::<u8>()?;
    file.take(length.into()).map(text)
}

/// The hashes of all parameters in a file with effects.
pub fn hashes(contents: &[u8]) -> Result<Vec<u32>> {
    let found = std::cell::RefCell::new(Vec::new());
    to_json(contents, &|hash| { found.borrow_mut().push(hash); None })?;
    let mut found = found.into_inner();
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

pub fn to_json(contents: &[u8], words: Words) -> Result<Value> {
    ensure!(is_fxdb(contents), "this is no file with effects (SGD5)");
    let mut file = Cursor { bytes: contents, at: 4 };
    if contents[3] == b'5' {
        file.take(8)?;
    }
    for _ in 0..file.get::<u32>()? {
        block(&mut file)?;
    }
    let shared = parameters(block(&mut file)?, words).context("the shared parameters")?;

    let (mut names, mut packed): (Vec<Vec<String>>, _) = (Vec::new(), Vec::new());
    for stage in STAGES {
        let mut own = Vec::new();
        for _ in 0..file.get::<u32>()? {
            let name = name(&mut file)?;
            file.take(1)?;
            packed.push((stage, name.clone(), block(&mut file)?));
            file.take(ABOUT_SHADER)?;
            block(&mut file)?;
            own.push(name);
        }
        names.push(own);
    }
    let shaders: Vec<Value> = packed.into_par_iter().map(|(stage, name, code)| {
        let read = || {
            let code = unpack(code)?;
            Ok::<_, nyxara_core::error::Error>(json!({ "name": name, "stage": stage, "size": code.len(), "bindings": bindings(&code)? }))
        };
        read().with_context(|| format!("the shader {name}"))
    }).collect::<Result<_>>()?;

    let mut effects = Vec::new();
    for _ in 0..file.get::<u32>()? {
        let name = name(&mut file)?;
        effects.push(effect(&mut file, &name, &names, words).with_context(|| format!("the effect {name}"))?);
    }
    Ok(json!({ "shared_parameters": shared, "effects": effects, "shaders": shaders }))
}

fn effect(file: &mut Cursor, name: &str, shaders: &[Vec<String>], words: Words) -> Result<Value> {
    file.take(4)?;
    let chosen = STAGES.iter().map(|_| numbers(file)).collect::<Result<Vec<_>>>()?;
    file.take(ABOUT_EFFECT)?;
    for size in SETTINGS {
        let count = file.get::<u32>()? as usize;
        file.take(count * size)?;
    }
    let techniques = numbers(file)?;
    let count = file.get::<u32>()? as usize;
    let passes = file.list::<[u8; RECORD]>(count)?;
    numbers(file)?;
    match file.get::<u32>()? {
        SHARED => {}
        length => drop(file.take(length as usize)?),
    }
    let parameters = parameters(block(file)?, words)?;
    block(file)?;
    for _ in 0..file.get::<u32>()? & 0xFF_FFFF {
        match file.get::<u32>()? {
            SHARED => file.take(4)?,
            length => file.take(length as usize)?,
        };
    }
    let names = block(file)?;
    let named = |at: usize| text(names.get(at..).unwrap_or(&[]));

    // the place of the name, a bit that is not known, the first pass and how many
    let techniques: Vec<Value> = techniques.into_iter().map(|word| {
        let [_, _, first, count] = word.to_le_bytes();
        json!({ "name": named((word & 0x7FFF) as usize), "first_pass": first, "passes": count })
    }).collect();
    let passes = passes.iter().map(|pass| {
        let mut shown = json!({ "name": named(u16::from_le_bytes([pass[14], pass[15]]).into()) });
        for (stage, number) in pass[..STAGES.len()].iter().enumerate().filter(|(_, number)| **number > 0) {
            let shader = chosen[stage].get(*number as usize - 1).and_then(|shader| shaders[stage].get(*shader as usize));
            shown[STAGES[stage]] = shader.with_context(|| format!("a pass has a {} shader that is not there", STAGES[stage]))?.as_str().into();
        }
        Ok(shown)
    }).collect::<Result<Vec<_>>>()?;
    Ok(json!({ "name": name, "techniques": techniques, "passes": passes, "parameters": parameters }))
}

fn parameters(table: &[u8], words: Words) -> Result<Vec<Value>> {
    let named = |hash: u32| words(hash).unwrap_or_else(|| format!("0x{hash:08X}"));
    let [things, variables] = value::<[u16; 2]>(table, 0).context("a table of parameters without a head")?.map(usize::from);
    let records: Vec<&[u8]> = table[8.min(table.len())..].chunks_exact(RECORD).take(things + variables).collect();
    ensure!(records.len() == things + variables, "a table with {things} parameters and {variables} variables that has {} bytes", table.len());
    // each starts with what it is and what sort of that; then four numbers of 16 bits and three of 32 bits
    let hash = |record: &[u8]| value(record, 16).unwrap_or(0);
    let variable = |record: &&[u8]| {
        let (count, at) = (value::<u16>(record, 2), value::<u32>(record, 4));
        json!({ "name": named(hash(record)), "type": variable_type(record[0]), "offset": at, "array": count })
    };
    let (mut out, mut shown) = (Vec::with_capacity(things), 0);
    for (number, record) in records[..things].iter().enumerate() {
        let [slot, count, way] = value::<[u16; 3]>(record, 2).unwrap_or_default();
        let [place, size] = value::<[u32; 2]>(record, 8).unwrap_or_default();
        out.push(match record[0] {
            SAMPLER => {
                // from the record's own start
                let own = table.get(8 + RECORD * number + place as usize..).filter(|own| place > 0 && !own.is_empty());
                json!({ "sampler": own.map_or_else(|| named(hash(record)), text), "slot": slot })
            }
            CONSTANTS => {
                let first = number + way as usize / RECORD;
                let own = if first < things { &[][..] } else { records.get(first..first + (count & 0x3FFF) as usize).context("a block of constants whose variables are not in the table")? };
                shown += own.len();
                json!({ "cbuffer": named(hash(record)), "register": slot, "size": size, "vars": own.iter().map(variable).collect::<Vec<_>>() })
            }
            kind => json!({ "name": named(hash(record)), "kind": sort(kind, record[1]), "register": slot }),
        });
    }
    ensure!(shown == variables, "{variables} variables, {shown} of them in a block of constants");
    Ok(out)
}

/// What a shader can read from or write to, by the two numbers a record has for it. The highest bit of the first is on
/// its own. A question mark is for what was guessed.
fn sort(kind: u8, form: u8) -> String {
    let name = match form {
        0 if kind & 0x7F == 0x02 => "Texture1D",
        1 => match kind & 0x7F {
            0x02 => "Texture2D",
            0x1C => "RWTexture2D",
            0x42 => "Texture2DArray",
            0x5C => "RWTexture2DArray",
            _ => "",
        },
        2 if kind & 0x7F == 0x02 => "Texture2DMS?",
        3 => match kind & 0x7F {
            0x02 => "Texture3D",
            0x1C => "RWTexture3D",
            _ => "",
        },
        4 => match kind & 0x7F {
            0x01 => "TypedBuffer",
            0x05 => "StructuredBuffer",
            0x07 => "ByteAddressBuffer",
            0x14 => "RWTypedBuffer",
            0x16 => "RWStructuredBuffer",
            0x18 => "RWByteAddressBuffer",
            _ => "",
        },
        _ => "",
    };
    match (name, kind >> 7) {
        ("", _) => format!("0x{kind:02X}/{form}"),
        (name, 0) => name.into(),
        (name, _) => format!("{name}(hi)"),
    }
}

fn variable_type(kind: u8) -> String {
    let known = [(1, "uint?"), (5, "int?"), (6, "int2?"), (9, "float"), (10, "float2"), (11, "float3"), (12, "float4"), (14, "float4x4")];
    known.iter().find(|known| known.0 == kind).map_or_else(|| format!("?{kind}"), |known| known.1.into())
}

/// The container of a shader.
fn unpack(code: &[u8]) -> Result<Vec<u8>> {
    let [mark, length, unpacked] = value::<[u32; 3]>(code, 0).context("its code is too short")?;
    ensure!(mark == 0xD_DCE7 && length as usize == code.len(), "its code is packed in a way that is not known");
    let mut container = Vec::new();
    DeflateDecoder::new(&code[12..]).take(u64::from(unpacked) + 1).read_to_end(&mut container)?;
    ensure!(container.len() == unpacked as usize && container.starts_with(b"DXBC"), "its code has {} bytes, and should be a container of {unpacked}", container.len());
    Ok(container)
}

/// What a shader takes, from the part of its container that tells it.
fn bindings(container: &[u8]) -> Result<Vec<Value>> {
    const TYPES: [&str; 10] = ["?0", "Sampler", "CBV", "SRV", "SRVRaw", "SRVStructured", "UAV", "UAVRaw", "UAVStructured", "UAVStructuredCounter"];
    const KINDS: [&str; 15] = [
        "?0", "Texture1D", "Texture2D", "Texture2DMS", "Texture3D", "TextureCube", "Texture1DArray", "Texture2DArray", "Texture2DMSArray", "TextureCubeArray",
        "TypedBuffer", "RawBuffer", "StructuredBuffer", "CBuffer", "Sampler",
    ];
    let label = |names: &[&str], number: u32| names.get(number as usize).map_or_else(|| number.to_string(), |name| name.to_string());
    let mut head = Cursor { bytes: container, at: 28 };
    for at in numbers(&mut head)? {
        let mut part = Cursor { bytes: container, at: at as usize };
        if part.take(4)? != b"PSV0" {
            continue;
        }
        let mut part = Cursor { bytes: block(&mut part)?, at: 0 };
        block(&mut part)?;
        let count = part.get::<u32>()? as usize;
        if count == 0 {
            break;
        }
        let size = part.get::<u32>()? as usize;
        ensure!(size >= 16, "what it takes is told in {size} bytes each");
        return part.take(count * size)?.chunks_exact(size).map(|one| {
            let mut one = values::<u32>(one).chain([0, 0]);
            let [kind, space, lower, upper, form] = std::array::from_fn(|_| one.next().unwrap_or(0));
            // a shorter one does not tell the form
            Ok(json!({ "type": label(&TYPES, kind), "kind": label(&KINDS, if size < 24 { 0 } else { form }), "space": space, "lower": lower, "upper": upper }))
        }).collect();
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use flate2::{write::DeflateEncoder, Compression};
    use nyxara_formats::metadata::fxdb::*;
    use std::io::Write;

    fn words(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    fn with_length(bytes: &[u8]) -> Vec<u8> {
        [&words(&[bytes.len() as u32])[..], bytes].concat()
    }

    fn record(kind: [u8; 2], short: [u16; 3], long: [u32; 2], hash: u32) -> Vec<u8> {
        [&kind[..], &short.map(u16::to_le_bytes).concat(), &words(&[long[0], long[1], hash, hash])].concat()
    }

    /// A file with one shader and one effect.
    fn file() -> Vec<u8> {
        let takes = [words(&[4, 0, 1, 24]), words(&[2, 1, 2, 2, 13, 0])].concat();
        let container = [b"DXBC", &[0; 24][..], &words(&[1, 36]), b"PSV0", &with_length(&takes)].concat();
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(&container).unwrap();
        let packed = packed.finish().unwrap();
        let code = [words(&[0xD_DCE7, packed.len() as u32 + 12, container.len() as u32]), packed].concat();
        let records = [
            record([SAMPLER, 4], [0, 0, 0], [121, 0], 1),
            record([CONSTANTS, 4], [2, 2, 48], [0, 32], 2),
            record([0x82, 1], [5, 0, 0], [0, 0], 0xC8E8_C282),
            record([12, 0], [0, 0, 0], [0, 0], 3),
            record([9, 0], [4, 16, 0], [0, 0], 4),
        ].concat();
        let table = [&[3, 0, 2, 0, 0, 0, 0, 0][..], &records, b"\0DiffuseSampler\0"].concat();
        let mut pass = [0; RECORD];
        (pass[0], pass[14]) = (1, 5);
        let effect = [
            &[3][..], b"Fx\0", &words(&[0, 1, 0, 0, 0, 0, 0, 0]), &[0; ABOUT_EFFECT], &words(&[0, 0, 0, 0, 1, 1 << 24 | 0x8000, 1]), &pass, &words(&[0, SHARED]),
            &with_length(&table), &with_length(b"?"), &words(&[2, SHARED, 7, 1]), b"?", &with_length(b"Tech\0Pass\0"),
        ].concat();
        [
            b"SGD5", &[0; 8][..], &words(&[1]), &with_length(b"group"), &with_length(&[0; 8]), &words(&[1]), &[5], b"VS_A\0", &[60], &with_length(&code), &[0; ABOUT_SHADER],
            &words(&[0, 0, 0, 0, 0, 0, 1]), &effect, &[1, 0, 0, 0, 0],
        ].concat()
    }

    #[test]
    fn a_shader_and_an_effect() {
        let json = to_json(&file(), &|hash| (hash == 0xC8E8_C282).then(|| "DiffuseTex".to_string())).unwrap();
        assert_eq!(json["shared_parameters"], json!([]));
        assert_eq!(json["effects"], json!([{
            "name": "Fx",
            "techniques": [{ "name": "Tech", "first_pass": 0, "passes": 1 }],
            "passes": [{ "name": "Pass", "VS": "VS_A" }],
            "parameters": [
                { "sampler": "DiffuseSampler", "slot": 0 },
                { "cbuffer": "0x00000002", "register": 2, "size": 32, "vars": [
                    { "name": "0x00000003", "type": "float4", "offset": 0, "array": 0 },
                    { "name": "0x00000004", "type": "float", "offset": 16, "array": 4 },
                ] },
                { "name": "DiffuseTex", "kind": "Texture2D(hi)", "register": 5 },
            ],
        }]));
        assert_eq!(json["shaders"][0]["bindings"], json!([{ "type": "CBV", "kind": "CBuffer", "space": 1, "lower": 2, "upper": 2 }]));
        assert_eq!((&json["shaders"][0]["name"], &json["shaders"][0]["stage"]), (&json!("VS_A"), &json!("VS")));
        for length in 0..file().len() - 5 {
            assert!(to_json(&file()[..length], &nyxara_formats::pso::no_words).is_err(), "{length}");
        }
    }

    #[test]
    fn numbers_without_a_name() {
        assert_eq!([sort(0x02, 4), sort(0x18, 4), sort(0x42, 1), sort(0x77, 9)], ["0x02/4", "RWByteAddressBuffer", "Texture2DArray", "0x77/9"]);
        assert_eq!([variable_type(14), variable_type(77)], ["float4x4", "?77"]);
    }

    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=<folder> cargo test --release -- --ignored"]
    fn the_effects_of_the_game() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let mut counts = Vec::new();
        for archive in ctx.all(&folder.join("shaders.rpf")).unwrap() {
            for entry in archive.entries.iter().filter(|entry| !archive.is_archive(entry)) {
                let Ok(contents) = archive.read(&ctx.exe, entry) else { continue };
                if !is_fxdb(&contents) {
                    continue;
                }
                let json = to_json(&contents, &nyxara_formats::pso::no_words).unwrap();
                let list = |of: &Value| of.as_array().map_or(0, Vec::len);
                let inside = |name: &str| json["effects"].as_array().into_iter().flatten().map(|effect| list(&effect[name])).sum::<usize>();
                counts.push([list(&json["effects"]), list(&json["shaders"]), inside("techniques"), inside("passes")]);
            }
        }
        counts.sort_unstable();
        println!("effects, shaders, techniques, passes: {counts:?}");
        assert!(counts.len() == 2 && counts.concat().iter().all(|count| *count > 0));
    }
}
