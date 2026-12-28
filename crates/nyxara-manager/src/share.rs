//! A profile as a short text that can be sent to a friend: the names, versions and pages of its mods, never the files.

use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use nyxara_core::error::{anyhow, Result};
use nyxara_manager::library::repo_of;
use nyxara_manager::manager::Mods;
use nyxara_manager::profiles::Entry;
use nyxara_manager::util::cut;
use serde_json::{json, Value};
use std::io::{Read, Write};

const START: &str = "NYX-";
const MAX_CODE: usize = 60_000;
const MAX_DATA: u64 = 400_000;
const MAX_MODS: usize = 500;
const MAX_TEXT: usize = 400;

/// One mod of a profile that came as a code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub name: String,
    pub version: String,
    pub on: bool,
    pub url: String,
    pub repo: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    pub name: String,
    pub by: String,
    pub mods: Vec<Wanted>,
}

/// The code for a profile. A mod is named by its page or GitHub project, so the other side can get it.
pub fn write(name: &str, entries: &[Entry], mods: &Mods, by: &str) -> Result<String> {
    let listed: Vec<Value> = entries.iter().filter_map(|entry| {
        let one = mods.get(&entry.id)?;
        Some(json!([entry.id, one.name, one.version, u8::from(entry.enabled), one.origin("url"), repo_of(one)]))
    }).collect();
    let mut pack = json!({"n": name, "m": listed});
    if !by.is_empty() { pack["b"] = by.into(); }
    let mut out = ZlibEncoder::new(Vec::new(), Compression::best());
    out.write_all(&serde_json::to_vec(&pack)?)?;
    Ok(START.to_string() + &BASE64_URL_SAFE_NO_PAD.encode(out.finish()?))
}

/// What a code says. Anything that is not a proper code is refused.
pub fn read(code: &str) -> Result<Pack> {
    unpack(code).ok_or_else(|| anyhow!("That code doesn't look right. Copy the whole code, from NYX- to the end."))
}

fn unpack(code: &str) -> Option<Pack> {
    let code: String = code.split_whitespace().collect();
    let body = code.strip_prefix(START).filter(|_| code.len() <= MAX_CODE)?;
    let packed = BASE64_URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).ok()?;
    let mut data = Vec::new();
    ZlibDecoder::new(&packed[..]).take(MAX_DATA + 1).read_to_end(&mut data).ok()?;
    let found: Value = serde_json::from_slice(&data).ok().filter(|_| data.len() as u64 <= MAX_DATA)?;
    let mods = found["m"].as_array().filter(|mods| mods.len() <= MAX_MODS)?.iter().map(|one| {
        let one = one.as_array().filter(|one| one.len() == 6)?;
        let text = |at: usize| one[at].as_str().filter(|text| text.chars().count() <= MAX_TEXT).map(str::to_string);
        let on = one[3].as_bool().or_else(|| one[3].as_i64().map(|on| on != 0))?;
        let page = text(4)?;
        let safe = pattern!(r#"^https://[A-Za-z0-9.-]{3,100}/[^\s"'<>\\]{0,300}$"#).is_match(&page);
        Some(Wanted { id: text(0)?, name: text(1)?, version: text(2)?, on, url: if safe { page } else { String::new() }, repo: text(5)? })
    }).collect::<Option<Vec<_>>>()?;
    Some(Pack { name: cut(found["n"].as_str()?, 48).into(), by: cut(found["b"].as_str().unwrap_or(""), 48).into(), mods })
}

#[cfg(test)]
mod tests {
    use nyxara_manager::records::Mod;
    use nyxara_manager::share::*;

    #[test]
    fn a_code_comes_back_as_it_was() {
        let one = Mod { id: "car".into(), name: "Car, größer".into(), version: "1.2".into(), github: "someone/car".into(), ..Mod::default() };
        let code = write("Fun", &[Entry { id: "car".into(), enabled: true }, Entry { id: "gone".into(), enabled: true }], &Mods::from_iter([("car".to_string(), one)]), "Me").unwrap();
        let pack = read(&format!(" {}\n{} ", &code[..20], &code[20..])).unwrap();
        assert_eq!((pack.name.as_str(), pack.by.as_str(), pack.mods.len()), ("Fun", "Me", 1));
        assert_eq!(pack.mods[0], Wanted { id: "car".into(), name: "Car, größer".into(), version: "1.2".into(), on: true, url: String::new(), repo: "someone/car".into() });
        for wrong in ["", "NYX-", "NYX-abc", &code[4..], &code[..code.len() - 6]] { assert!(read(wrong).is_err(), "{wrong}"); }
    }

    #[test]
    fn codes_of_the_version_before_are_read() {
        // made by the version in Python
        let pack = read("NYX-eNqrVspTslJyK81T0lHKVbKKjlZKTiwCsp3BpKGekZKOoY5SRklJQbGVvn56SaKZbm5-SrFecn6ufoU-RG1xfm5qfl4qmBcbq6OUBDTRN1WpFgC6mBsK").unwrap();
        assert_eq!((pack.name.as_str(), pack.by.as_str()), ("Fun", "Me"));
        assert_eq!(pack.mods, [Wanted { id: "car".into(), name: "Car".into(), version: "1.2".into(), on: true, url: "https://gta6-mods.com/x/car".into(), repo: "someone/car".into() }]);
    }
}
