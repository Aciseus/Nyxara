//! What the type files (type 74, `.ztyp`) say about each model of the map: how large it is, how far away it is still drawn, at which
//! hours it is there, and the file that its shape is in.

use nyxara_core::error::Result;
use nyxara_core::resource::value;
use nyxara_formats::pso::{named, Layout};
use serde_json::{json, Value};

const MODEL: u32 = 0x82D6_FC83;
/// The same with hours: a lit window, or a neon sign.
const TIMED: u32 = 0x76B0_C56C;
const HOURS: u32 = 0x8609_D52C;
/// Kinds of members: a number, and three of them.
const FLOAT: u8 = 0x21;
const POINT: u8 = 0x32;

#[derive(Debug, PartialEq)]
pub struct Size {
    pub name: u32,
    pub limits: Option<[[f32; 3]; 2]>,
    pub middle: Option<[f32; 3]>,
    pub radius: Option<f32>,
    /// How far away it is drawn, and how near its best textures are there.
    pub reach: Option<f32>,
    pub textures: Option<f32>,
    /// A bit for each hour, from midnight on; None if it is always there.
    pub hours: Option<u32>,
    /// The name of its shape, and the 64-bit hash of its path.
    pub shape: u32,
    pub path: u64,
}

pub fn read(bytes: &[u8], first: usize) -> Result<Vec<Size>> {
    let layout = Layout::open(bytes, first)?;
    let mut all = Vec::new();
    for class in [MODEL, TIMED] {
        if !layout.size(class).is_some_and(|size| (0x8C..=1024).contains(&size)) { continue; }
        let hours = layout.place(class, HOURS);
        let number = |record: &[u8], at: u32| value::<f32>(record, at as usize).filter(|number| layout.has(class, at, FLOAT) && number.is_finite() && *number >= 0.0);
        let point = |record: &[u8], at: u32| value::<[f32; 3]>(record, at as usize).filter(|point| layout.has(class, at, POINT) && point.iter().all(|number| number.is_finite()));
        all.extend(layout.records(class).filter_map(|record| Some(Size {
            name: value(record, 0x74).filter(|name| *name != 0)?,
            limits: point(record, 0x40).zip(point(record, 0x4C)).map(|(low, high)| [low, high]),
            middle: point(record, 0x58),
            radius: number(record, 0x64),
            reach: number(record, 0x38),
            textures: number(record, 0x70),
            hours: hours.and_then(|at| value::<u32>(record, at)).map(|bits| bits & 0xFF_FFFF),
            shape: value(record, 0x88)?,
            path: value(record, 8)?,
        })));
    }
    Ok(all)
}

/// The hours as somebody reads them: "20-6" is from 20:00 until 6:00.
fn times(bits: u32) -> Vec<String> {
    let shown = |hour: u32| bits >> (hour % 24) & 1 == 1;
    if bits == 0xFF_FFFF { return vec!["0-24".into()]; }
    (0..24).filter(|&hour| shown(hour) && !shown(hour + 23)).map(|from| format!("{from}-{}", (1..24).map(|more| from + more).find(|&hour| !shown(hour)).unwrap_or(from) % 24)).collect()
}

impl Size {
    pub fn json(&self, words: &dyn Fn(u32) -> Option<String>, file: Option<&str>, types: &str) -> Value {
        let size = self.limits.map(|[low, high]| std::array::from_fn::<f32, 3, _>(|axis| high[axis] - low[axis]));
        json!({
            "name": named(self.name, words), "hash": format!("{:08x}", self.name), "size": size, "low": self.limits.map(|both| both[0]), "high": self.limits.map(|both| both[1]),
            "middle": self.middle, "radius": self.radius, "drawn_up_to": self.reach, "best_textures_up_to": self.textures, "hours": self.hours.map(times),
            "shape": named(self.shape, words), "file": file, "from": types,
        })
    }
}

/// Files for tests, of other crates too.
#[cfg(any(test, feature = "testing"))]
pub mod making {
    use nyxara_core::resource::making::{floats, Put as _};
    use nyxara_formats::pso::making::{Making, Put};
    use nyxara_formats::world::sizes::{HOURS, MODEL, TIMED};

    /// A type file with one model, which is only there at `hours` if these are given.
    pub fn types(name: u32, hours: Option<u32>) -> (Vec<u8>, u64) {
        let class = if hours.is_some() { TIMED } else { MODEL };
        let mut record = vec![0; 0x90];
        record.put(8, 0x1234u64.to_le_bytes());
        for (at, numbers) in [(0x38, &[150.0][..]), (0x40, &[-1.0, -2.0, 0.0]), (0x4C, &[1.0, 2.0, 5.0]), (0x58, &[0.0, 0.0, 2.5]), (0x64, &[3.5]), (0x70, &[60.0])] { record.put(at, floats(numbers)); }
        for (at, word) in [(0x74, name), (0x88, 0x55), (0x8C, hours.unwrap_or(0))] { record.put(at, word.to_le_bytes()); }
        let mut members = vec![(1, 0x38, 0x21, 0, 0), (2, 0x40, 0x32, 0, 0), (3, 0x4C, 0x32, 0, 0), (4, 0x58, 0x32, 0, 0), (5, 0x64, 0x21, 0, 0), (6, 0x70, 0x21, 0, 0)];
        if hours.is_some() { members.push((HOURS, 0x8C, 21, 0, 0)); }
        Making::default().class(class, 0x90, &members).block(class, &[Put::Raw(record)]).resource(1)
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::world::sizes::*;
    use nyxara_formats::world::sizes::making::types;

    #[test]
    fn what_a_type_file_says() {
        let (bytes, first) = types(0x77, None);
        let found = read(&bytes, first as usize).unwrap();
        assert_eq!((found.len(), found[0].name, found[0].path, found[0].shape, found[0].reach, found[0].hours), (1, 0x77, 0x1234, 0x55, Some(150.0), None));
        let made = found[0].json(&|word| (word == 0x77).then(|| "house".into()), Some("a.rpf/house.zdr"), "b.rpf/types");
        assert_eq!((&made["name"], &made["size"], &made["radius"], &made["shape"], &made["hours"]), (&json!("house"), &json!([2.0, 4.0, 5.0]), &json!(3.5), &json!("0x00000055"), &Value::Null));

        let (bytes, first) = types(0x78, Some(0xAB00_0001 | 1 << 23));
        assert_eq!(read(&bytes, first as usize).unwrap()[0].hours.map(times), Some(vec!["23-1".to_string()]));
    }

    #[test]
    fn hours_as_times() {
        assert_eq!((times(0xFF_FFFF), times(0), times(0b111 | 1 << 12)), (vec!["0-24".to_string()], vec![], vec!["0-3".to_string(), "12-13".to_string()]));
    }
}
