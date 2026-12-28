//! Writes Alembic files (`.abc`) with curves that stand still, in the form called Ogawa.
//!
//! Such a file is a tree. A group is the number of its children and where each of them starts; what starts with the highest bit set
//! is no group but data: its length and its bytes. The head has the place of the first group, whose children are: the version of
//! the form, that of the library, the tree of objects, words about the file, the times, and the texts that say what things are.
//!
//! An object is a group with its properties, then its own objects, then a list of their names. Properties are groups as well, with
//! a list of what they are at the end. In both lists a text that says what a thing is stands as its number in the texts above.
//! Every value has 16 bytes in front of it, by which programs know equal ones.

use sha2::{Digest, Sha256};

/// The hairs of one object.
#[derive(Default)]
pub struct Curves {
    pub name: String,
    /// The number and the name of the group it is in.
    pub group: i32,
    pub sort: String,
    /// Whether these are the lines between which others grow.
    pub guide: bool,
    /// How many points each curve has, and all of them one after the other, in centimetres.
    pub counts: Vec<i32>,
    pub points: Vec<[f32; 3]>,
    /// For each point how wide the curve is, and its colour, linear. Either may be empty, like the next two.
    pub widths: Vec<f32>,
    pub colours: Vec<[f32; 3]>,
    /// For each curve where it starts on the picture of the skin, and the number of its bundle.
    pub roots: Vec<[f32; 2]>,
    pub clumps: Vec<i32>,
}

const DATA: u64 = 1 << 63;

/// The 16 bytes by which equal values are known.
fn key(bytes: &[u8]) -> [u8; 16] {
    let sum = Sha256::digest(bytes);
    std::array::from_fn(|at| sum[at])
}

/// The kinds of numbers, as the file counts them.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bool = 0,
    Byte = 1,
    Whole = 6,
    Float = 10,
    Double = 11,
    Text = 12,
}

/// A property that is written already: what the list says of it, and where it is.
struct Property {
    about: Vec<u8>,
    place: u64,
}

pub struct Archive {
    name: String,
    out: Vec<u8>,
    /// What things are. Each text is there once.
    texts: Vec<String>,
}

impl Archive {
    pub fn new(name: &str) -> Archive {
        // the place of the first group is put in at the end; 0xFF says that the file is whole
        let mut out = b"Ogawa\xFF\0\x01".to_vec();
        out.extend([0; 8]);
        Archive { name: name.into(), out, texts: Vec::new() }
    }

    fn data(&mut self, bytes: &[u8]) -> u64 {
        if bytes.is_empty() { return DATA; }
        let place = self.out.len() as u64;
        self.out.extend((bytes.len() as u64).to_le_bytes());
        self.out.extend(bytes);
        place | DATA
    }

    fn group(&mut self, children: &[u64]) -> u64 {
        if children.is_empty() { return 0; }
        let place = self.out.len() as u64;
        self.out.extend((children.len() as u64).to_le_bytes());
        for child in children { self.out.extend(child.to_le_bytes()); }
        place
    }

    /// The number of a text that says what something is. 0 is for none.
    fn text(&mut self, text: &str) -> u32 {
        if text.is_empty() { return 0; }
        let known = self.texts.iter().position(|known| known == text).unwrap_or_else(|| { self.texts.push(text.into()); self.texts.len() - 1 });
        known as u32 + 1
    }

    /// The first word of a property says its form (0 a group of others, 1 one value, 2 a list, 3 a list with one item), how many bytes
    /// its numbers have in the list (2: four), its kind of number and how many are one item, and that it never changes.
    fn property(&mut self, name: &str, what: &str, form: u32, kind: Option<(Kind, u32)>, place: u64) -> Property {
        const FOUR_BYTES: u32 = 2 << 2;
        const SAME_LENGTHS: u32 = 0x400;
        const NEVER_CHANGES: u32 = 0x800;
        let mut word = form | FOUR_BYTES | self.text(what) << 20;
        let mut about = Vec::new();
        if let Some((kind, items)) = kind {
            word |= (kind as u32) << 4 | items << 12 | NEVER_CHANGES | SAME_LENGTHS;
            about.extend(1u32.to_le_bytes()); // one time
        }
        about.splice(0..0, word.to_le_bytes());
        about.extend((name.len() as u32).to_le_bytes());
        about.extend(name.as_bytes());
        Property { about, place }
    }

    fn value(&mut self, bytes: &[u8]) -> u64 {
        let mut whole = key(bytes).to_vec();
        whole.extend(bytes);
        self.data(&whole)
    }

    fn one(&mut self, name: &str, what: &str, kind: Kind, items: u32, bytes: &[u8]) -> Property {
        let value = self.value(bytes);
        let place = self.group(&[value]);
        self.property(name, what, 1, Some((kind, items)), place)
    }

    fn list(&mut self, name: &str, what: &str, kind: Kind, items: u32, bytes: &[u8], count: usize) -> Property {
        let value = self.value(bytes);
        // how many there are follows from the length, but not with texts
        let size = if kind == Kind::Text { self.data(&(count as u64).to_le_bytes()) } else { DATA };
        let place = self.group(&[value, size]);
        self.property(name, what, if count == 1 { 3 } else { 2 }, Some((kind, items)), place)
    }

    /// The group of some properties, with the list of what they are.
    fn properties(&mut self, all: &[Property]) -> u64 {
        if all.is_empty() { return 0; }
        let mut places: Vec<u64> = all.iter().map(|property| property.place).collect();
        let list: Vec<u8> = all.iter().flat_map(|property| &property.about).copied().collect();
        places.push(self.data(&list));
        self.group(&places)
    }

    fn compound(&mut self, name: &str, what: &str, all: &[Property]) -> Property {
        let place = self.properties(all);
        self.property(name, what, 0, None, place)
    }

    /// An object: its properties and the objects in it, each with its name, what it is and its place.
    fn object(&mut self, properties: &[Property], inner: &[(String, String, u64)]) -> u64 {
        let mut places = vec![self.properties(properties)];
        let mut list = Vec::new();
        for (name, what, place) in inner {
            places.push(*place);
            list.extend((name.len() as u32).to_le_bytes());
            list.extend(name.as_bytes());
            // the texts are few: far less than the 255 that would fit
            list.push(self.text(what) as u8);
        }
        // by these a program knows whether two objects are the same
        list.extend(key(&places.iter().flat_map(|place| place.to_le_bytes()).collect::<Vec<_>>()));
        list.extend(key(&list));
        places.push(self.data(&list));
        self.group(&places)
    }

    /// A place in space where everything is as it was: its things stand where they say.
    fn unmoved(&mut self, more: Option<Property>) -> Property {
        let mut all = vec![self.one(".inherits", "", Kind::Bool, 1, &[1])];
        all.extend(more);
        self.compound(".xform", &schema("AbcGeom_Xform_v3", ""), &all)
    }

    fn curves(&mut self, curves: &Curves) -> u64 {
        let floats = |list: &mut dyn Iterator<Item = f32>| -> Vec<u8> { list.flat_map(f32::to_le_bytes).collect() };
        let wholes = |list: &[i32]| -> Vec<u8> { list.iter().flat_map(|number| number.to_le_bytes()).collect() };
        let count = curves.counts.len();
        let (low, high) = curves.points.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(low, high), p| ([0, 1, 2].map(|k| low[k].min(p[k].into())), [0, 1, 2].map(|k| high[k].max(p[k].into()))));
        let limits: Vec<u8> = low.iter().chain(&high).flat_map(|v| if curves.points.is_empty() { 0.0 } else { *v }.to_le_bytes()).collect();

        let own = |scope: &str, kind: &str, items: u32, more: &str| format!("arrayExtent=1;geoScope={scope};{more}isGeomParam=true;podExtent={items};podName={kind}");
        let mut named = vec![
            self.list("groom_group_id", &own("con", "int32_t", 1, ""), Kind::Whole, 1, &wholes(&[curves.group]), 1),
            self.list("groom_group_name", &own("con", "string", 1, ""), Kind::Text, 1, &[curves.sort.as_bytes(), b"\0"].concat(), 1),
            self.list("groom_id", &own("uni", "int32_t", 1, ""), Kind::Whole, 1, &wholes(&(0..count as i32).collect::<Vec<_>>()), count),
        ];
        if curves.guide { named.push(self.list("groom_guide", &own("con", "int32_t", 1, ""), Kind::Whole, 1, &wholes(&[1]), 1)); }
        let widths = floats(&mut curves.widths.iter().copied());
        if !curves.widths.is_empty() { named.push(self.list("groom_width", &own("vtx", "float32_t", 1, ""), Kind::Float, 1, &widths, curves.widths.len())); }
        if !curves.roots.is_empty() {
            let roots = floats(&mut curves.roots.iter().flatten().copied());
            named.push(self.list("groom_root_uv", &own("uni", "float32_t", 2, "interpretation=vector;"), Kind::Float, 2, &roots, curves.roots.len()));
        }
        if !curves.clumps.is_empty() { named.push(self.list("groom_clumpid", &own("uni", "int32_t", 1, ""), Kind::Whole, 1, &wholes(&curves.clumps), curves.clumps.len())); }
        if !curves.colours.is_empty() {
            let colours = floats(&mut curves.colours.iter().flatten().copied());
            named.push(self.list("groom_color", &own("vtx", "float32_t", 3, "interpretation=rgb;"), Kind::Float, 3, &colours, curves.colours.len()));
        }
        let mut all = vec![
            self.one(".selfBnds", "interpretation=box", Kind::Double, 6, &limits),
            self.list("P", "geoScope=vtx;interpretation=point", Kind::Float, 3, &floats(&mut curves.points.iter().flatten().copied()), curves.points.len()),
            self.list("nVertices", "", Kind::Whole, 1, &wholes(&curves.counts), count),
            // straight pieces, open at both ends, of no basis
            self.one("curveBasisAndType", "", Kind::Byte, 4, &[1, 0, 0, 0]),
        ];
        if !curves.widths.is_empty() { all.push(self.list("width", &own("vtx", "float32_t", 1, ""), Kind::Float, 1, &widths, curves.widths.len())); }
        all.push(self.compound(".arbGeomParams", "", &named));
        let shape = self.compound(".geom", &schema("AbcGeom_Curve_v2", "AbcGeom_GeomBase_v1"), &all);
        let shape = self.object(&[shape], &[]);
        let place = self.unmoved(None);
        self.object(&[place], &[(format!("{}Shape", curves.name), object_schema("AbcGeom_Curve_v2", ".geom", "AbcGeom_GeomBase_v1"), shape)])
    }

    /// Writes the file with one object for each of these, all in one with the file's name.
    pub fn write(mut self, all: &[Curves]) -> Vec<u8> {
        let place = object_schema("AbcGeom_Xform_v3", ".xform", "");
        let inner: Vec<_> = all.iter().map(|curves| (curves.name.clone(), place.clone(), self.curves(curves))).collect();
        // which version of Unreal's list of names these are
        let version = [("groom_version_major", 1i32), ("groom_version_minor", 5)].map(|(name, number)| self.one(name, "", Kind::Whole, 1, &number.to_le_bytes()));
        let version = self.compound(".userProperties", "", &version);
        let whole = self.unmoved(Some(version));
        let whole = self.object(&[whole], &inner);
        let name = self.name.clone();
        let top = self.object(&[], &[(name, place, whole)]);

        let (form, library) = (self.data(&0i32.to_le_bytes()), self.data(&10_800i32.to_le_bytes()));
        let about = self.data(concat!("_ai_Application=Nyxara ", env!("CARGO_PKG_VERSION")).as_bytes());
        // one row of times: a single one, at 0
        let mut times = 1u32.to_le_bytes().to_vec();
        times.extend(1f64.to_le_bytes());
        times.extend(1u32.to_le_bytes());
        times.extend(0f64.to_le_bytes());
        let times = self.data(&times);
        let texts: Vec<u8> = self.texts.iter().flat_map(|text| std::iter::once(text.len() as u8).chain(text.bytes())).collect();
        let texts = self.data(&texts);
        let first = self.group(&[form, library, top, about, times, texts]);
        self.out[8..16].copy_from_slice(&first.to_le_bytes());
        self.out
    }
}

fn schema(name: &str, base: &str) -> String {
    if base.is_empty() { format!("schema={name}") } else { format!("schema={name};schemaBaseType={base}") }
}

fn object_schema(name: &str, property: &str, base: &str) -> String {
    format!("{};schemaObjTitle={name}:{property}", schema(name, base))
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::alembic::*;

    fn word(file: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(file[at..at + 8].try_into().unwrap())
    }

    fn children(file: &[u8], place: u64) -> Vec<u64> {
        assert!(place & DATA == 0, "this is data");
        if place == 0 { return Vec::new(); }
        (0..word(file, place as usize) as usize).map(|n| word(file, place as usize + 8 + 8 * n)).collect()
    }

    fn data(file: &[u8], place: u64) -> &[u8] {
        assert!(place & DATA != 0, "this is a group");
        let at = (place & !DATA) as usize;
        if at == 0 { return &[]; }
        &file[at + 8..at + 8 + word(file, at) as usize]
    }

    /// The names in the list of a group of properties.
    fn names(file: &[u8], place: u64) -> Vec<(String, u32, u64)> {
        let all = children(file, place);
        let list = data(file, *all.last().unwrap());
        let (mut at, mut out) = (0, Vec::new());
        let number = |at: usize| u32::from_le_bytes(list[at..at + 4].try_into().unwrap());
        while at < list.len() {
            let info = number(at);
            at += if info & 3 == 0 { 4 } else { 8 };
            let length = number(at) as usize;
            out.push((String::from_utf8(list[at + 4..at + 4 + length].to_vec()).unwrap(), info, all[out.len()]));
            at += 4 + length;
        }
        assert_eq!(out.len() + 1, all.len());
        out
    }

    #[test]
    fn a_file_reads_back() {
        let curves = Curves { name: "hair".into(), group: 3, sort: "hair".into(), counts: vec![2, 3], points: (0..5).map(|n| [n as f32, 0.0, 1.0]).collect(), widths: vec![0.04; 5], colours: vec![[0.1, 0.2, 0.3]; 5], roots: vec![[0.5, 0.25]; 2], clumps: vec![0, 9], guide: false };
        let guides = Curves { name: "hair_guides".into(), guide: true, counts: vec![2], points: vec![[0.0; 3]; 2], ..Default::default() };
        let file = Archive::new("cs_x").write(&[curves, guides]);
        assert_eq!(&file[..8], b"Ogawa\xFF\0\x01");
        let first = children(&file, word(&file, 8));
        assert_eq!(first.len(), 6);
        assert_eq!((data(&file, first[0]), data(&file, first[4]).len()), (&[0u8; 4][..], 24));
        let top = children(&file, first[2]);
        assert_eq!((top.len(), top[0]), (3, 0), "no properties, one object, the list of names");
        let whole = children(&file, top[1]);
        assert_eq!(whole.len(), 4);
        let hair = children(&file, whole[1]);
        let shape = children(&file, hair[1]);
        let geometry = names(&file, shape[0]);
        assert_eq!(geometry[0].0, ".geom");
        let all = names(&file, geometry[0].2);
        assert_eq!(all.iter().map(|one| &one.0[..]).collect::<Vec<_>>(), [".selfBnds", "P", "nVertices", "curveBasisAndType", "width", ".arbGeomParams"]);
        let points = data(&file, children(&file, all[1].2)[0]);
        assert_eq!((points.len(), &points[16 + 12..16 + 16]), (16 + 60, &1f32.to_le_bytes()[..]));
        assert_eq!((all[1].1 >> 4 & 15, all[1].1 >> 12 & 255, all[1].1 & 3), (10, 3, 2), "a list of three floats each");
        let named = names(&file, all[5].2);
        assert_eq!(named.iter().map(|one| &one.0[..]).collect::<Vec<_>>(), ["groom_group_id", "groom_group_name", "groom_id", "groom_width", "groom_root_uv", "groom_clumpid", "groom_color"]);
        assert_eq!(&data(&file, children(&file, named[1].2)[0])[16..], b"hair\0");
        let guides = names(&file, names(&file, children(&file, children(&file, whole[2])[1])[0])[0].2);
        assert!(names(&file, guides.last().unwrap().2).iter().any(|one| one.0 == "groom_guide"));
    }
}
