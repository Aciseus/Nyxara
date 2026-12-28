//! Models as Wavefront OBJ, for programs that do not open glTF: the shapes with their normals and where their pictures go, a list
//! of materials, and the pictures. It has no bones and no movements.

use nyxara_core::safe;
use nyxara_formats::model::{drawn, upright, Drawable, Finish, PANE};
use std::collections::HashMap;
use std::fmt::Write;

/// What a picture of normals is called in the list of materials.
const BUMPS: &str = "map_Bump";

/// The files of a model by their names. `png` makes the pictures.
pub fn files(name: &str, drawables: &[Drawable], png: &mut dyn FnMut(u64) -> Option<Vec<u8>>) -> Vec<(String, Vec<u8>)> {
    let name = safe(name).replace('/', "_");
    let mut shapes = format!("mtllib {name}.mtl\n");
    let mut materials = String::new();
    let mut pictures: Vec<(String, Vec<u8>)> = Vec::new();
    // by the hash and by whether it is one of normals
    let mut known: HashMap<(u64, bool), Option<String>> = HashMap::new();
    // OBJ counts from 1, over the whole file
    let (mut points, mut places, mut normals) = (1usize, 1usize, 1usize);
    for (number, drawable) in drawables.iter().enumerate() {
        let own = if drawable.name.is_empty() { format!("{name}_{number}") } else { drawable.name.replace(char::is_whitespace, "_") };
        let mut made = Vec::new();
        for (part, geometry) in drawable.geometries.iter().enumerate() {
            let material = format!("{own}_{}", geometry.shader);
            if !made.contains(&geometry.shader) {
                made.push(geometry.shader);
                let mut picture = |list: &[Option<u64>], line: &str| {
                    let Some(hash) = list.get(geometry.shader).copied().flatten() else { return String::new() };
                    let normals = line == BUMPS;
                    let file = known.entry((hash, normals)).or_insert_with(|| {
                        let file = format!("{name}_{}.png", pictures.len() + 1);
                        let png = png(hash)?;
                        pictures.push((file.clone(), if normals { upright(&png).unwrap_or(png) } else { png }));
                        Some(file)
                    });
                    file.as_ref().map_or(String::new(), |file| format!("{line} {file}\n"))
                };
                let (colours, bumps) = (picture(&drawable.diffuse, "map_Kd"), picture(&drawable.bump, BUMPS));
                let clear = drawable.clear.get(geometry.shader).copied().unwrap_or(drawn::SOLID);
                let [red, green, blue, there] = match drawable.finish.get(geometry.shader).copied().flatten() {
                    _ if clear == drawn::UNSEEN || clear == drawn::LAID && colours.is_empty() => [1.0, 1.0, 1.0, 0.0],
                    Some(Finish { colour, .. }) => colour,
                    None if clear == drawn::SHEER && colours.is_empty() => PANE,
                    None => [1.0; 4],
                };
                // the same picture says how much of it is there
                let holes = if clear == drawn::SOLID || clear == drawn::UNSEEN { String::new() } else { colours.replace("map_Kd", "map_d") };
                let _ = write!(materials, "newmtl {material}\nKd {red} {green} {blue}\nKs 0.04 0.04 0.04\nd {there}\nillum 2\n{colours}{holes}{bumps}\n");
            }
            let _ = write!(shapes, "o {own}_{part}\nusemtl {material}\n");
            // y is up there, as in glTF
            for [x, y, z] in &geometry.positions { let _ = writeln!(shapes, "v {x} {z} {}", -y); }
            let uvs = geometry.uvs.as_deref().filter(|uvs| uvs.len() == geometry.positions.len()).unwrap_or_default();
            for [u, v] in uvs { let _ = writeln!(shapes, "vt {u} {}", 1.0 - v); }
            let shine = if geometry.normals.len() == geometry.positions.len() { &geometry.normals[..] } else { &[] };
            for [x, y, z] in shine { let _ = writeln!(shapes, "vn {x} {z} {}", -y); }
            for corners in geometry.indices.chunks_exact(3) {
                shapes.push('f');
                for corner in corners.iter().map(|corner| *corner as usize) {
                    let _ = match (uvs.is_empty(), shine.is_empty()) {
                        (false, false) => write!(shapes, " {}/{}/{}", points + corner, places + corner, normals + corner),
                        (false, true) => write!(shapes, " {}/{}", points + corner, places + corner),
                        (true, false) => write!(shapes, " {}//{}", points + corner, normals + corner),
                        (true, true) => write!(shapes, " {}", points + corner),
                    };
                }
                shapes.push('\n');
            }
            (points, places, normals) = (points + geometry.positions.len(), places + uvs.len(), normals + shine.len());
        }
    }
    let mut files = vec![(format!("{name}.obj"), shapes.into_bytes()), (format!("{name}.mtl"), materials.into_bytes())];
    files.extend(pictures);
    files
}

#[cfg(test)]
mod tests {
    use nyxara_formats::model::Geometry;
    use nyxara_formats::models::obj::*;

    #[test]
    fn shapes_materials_and_pictures() {
        let shape = |shader: usize, uvs: bool| Geometry { shader, indices: vec![0, 1, 2], positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 2.0, 3.0]], uvs: uvs.then(|| vec![[0.0, 0.25]; 3]), normals: if uvs { vec![[0.0, 0.0, 1.0]; 3] } else { Vec::new() }, ..Default::default() };
        let drawable = Drawable { name: "a box".into(), geometries: vec![shape(0, true), shape(1, false), shape(0, true)], diffuse: vec![Some(7), Some(7)], bump: vec![None, Some(8)], ..Default::default() };
        let files = files("x/thing", &[drawable], &mut |hash| (hash == 7).then(|| vec![1, 2]));
        assert_eq!(files.iter().map(|file| &file.0[..]).collect::<Vec<_>>(), ["x_thing.obj", "x_thing.mtl", "x_thing_1.png"]);
        let (shapes, materials) = (String::from_utf8(files[0].1.clone()).unwrap(), String::from_utf8(files[1].1.clone()).unwrap());
        assert!(shapes.contains("v 0 3 -2\n") && shapes.contains("vt 0 0.75\n") && shapes.contains("vn 0 1 -0\n"), "{shapes}");
        let faces: Vec<&str> = shapes.lines().filter(|line| line.starts_with('f')).collect();
        assert_eq!(faces, ["f 1/1/1 2/2/2 3/3/3", "f 4 5 6", "f 7/4/4 8/5/5 9/6/6"]);
        assert_eq!((materials.matches("newmtl").count(), materials.matches("map_Kd x_thing_1.png").count(), materials.contains("map_Bump")), (2, 2, false));
    }

    #[test]
    fn colours_glass_and_what_is_not_shown() {
        let shape = |shader: usize| Geometry { shader, indices: vec![0, 1, 2], positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 2.0, 3.0]], ..Default::default() };
        let finish = Finish { colour: [0.5, 0.25, 0.0, 1.0], metal: 0.0, rough: 0.4 };
        let drawable = Drawable {
            geometries: (0..4).map(shape).collect(), diffuse: vec![None, Some(7), None, None], finish: vec![Some(finish)],
            clear: vec![drawn::SOLID, drawn::SHEER, drawn::SHEER, drawn::UNSEEN], ..Default::default()
        };
        let files = files("it", &[drawable], &mut |_| Some(vec![1]));
        let materials = String::from_utf8(files[1].1.clone()).unwrap();
        let of = |number: usize| materials.split("newmtl ").nth(number + 1).unwrap();
        assert!(of(0).contains("Kd 0.5 0.25 0\n") && of(0).contains("\nd 1\n") && !of(0).contains("map_"), "{materials}");
        assert!(of(1).contains("map_Kd it_1.png\nmap_d it_1.png\n"), "{materials}");
        assert!(of(2).contains("\nd 0.4\n") && of(3).contains("\nd 0\n"), "{materials}");
    }

    #[test]
    fn normals_are_upright() {
        let shape = Geometry { indices: vec![0, 1, 2], positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 2.0, 3.0]], ..Default::default() };
        // the same picture as colours and as normals
        let drawable = Drawable { geometries: vec![shape], diffuse: vec![Some(7)], bump: vec![Some(7)], ..Default::default() };
        let files = files("it", &[drawable], &mut |_| nyxara_formats::picture::quick_png(1, 1, &[128, 218, 0, 255]).ok());
        let pixels = |at: usize| nyxara_formats::picture::Picture::read(&files[at].1).unwrap().bytes;
        assert_eq!((pixels(2), pixels(3)), (vec![128, 218, 0, 255], vec![128, 37, 217, 255]));
        let materials = String::from_utf8(files[1].1.clone()).unwrap();
        assert!(materials.contains("map_Kd it_1.png\nmap_Bump it_2.png\n"), "{materials}");
    }
}
