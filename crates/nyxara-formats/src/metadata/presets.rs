//! The list of material presets (`SPS1`): which shader each one is made with, and when it is drawn. A row is two texts with their
//! lengths before them, and a number. The first text begins with a digit for the group that the preset is of.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Cursor;
use serde_json::{json, Value};

pub fn is_one(contents: &[u8]) -> bool {
    contents.starts_with(b"SPS1")
}

pub fn to_json(contents: &[u8]) -> Result<Value> {
    ensure!(is_one(contents), "this is no list of material presets");
    let mut file = Cursor { bytes: contents, at: 0 };
    file.take(4)?;
    let count = file.get::<u32>()?;
    let text = |file: &mut Cursor| -> Result<String> {
        let length = file.get::<u8>()?;
        let bytes = file.take(length.into())?;
        Ok(String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or_default()).into_owned())
    };
    let row = |_| {
        let (preset, shader, order) = (text(&mut file)?, text(&mut file)?, file.get::<u8>()?);
        let group = preset.chars().next().and_then(|letter| letter.to_digit(10));
        Ok(json!({ "preset": if group.is_some() { &preset[1..] } else { &preset[..] }, "group": group, "shader": shader, "drawn": order }))
    };
    let rows: Vec<Value> = (0..count).map(row).collect::<Result<_>>().context("the list ends in the middle of a preset")?;
    Ok(rows.into())
}

#[cfg(test)]
mod tests {
    use nyxara_formats::metadata::presets::*;

    #[test]
    fn rows() {
        let file = b"SPS1\x02\0\0\0\x051a/b\0\x07normal\0\x03\x04abc\0\x02x\0\x00";
        assert_eq!(to_json(file).unwrap(), json!([{ "preset": "a/b", "group": 1, "shader": "normal", "drawn": 3 }, { "preset": "abc", "group": null, "shader": "x", "drawn": 0 }]));
        assert!(to_json(&file[..file.len() - 1]).is_err() && to_json(b"SPS2").is_err());
    }
}
