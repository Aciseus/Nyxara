//! Collision shapes (type 6, `.zbn`): what the game's physics bumps into, as triangles.
//!
//! A shape has its kind at +0x10. Kind 6 is a group: u16 +0x98 shapes, with their addresses at the address +0x70 has
//! and a matrix of 4 x 4 floats each at the one +0x78 has. Kind 5 is a mesh of u32 +0xD0 corners (three i16 each, from
//! address +0xB0), which stand at `corner * scale + middle` (floats at +0x90 and +0xA0), and u32 +0xD4 solids of 16
//! bytes (from address +0x88). The byte +3 of a solid says what it is; its corners are given by number, of which the
//! highest bit means something else:
//!
//! - 0, a triangle: corners at +4, +6 and +8
//! - 1, a ball: its middle at +0, its radius as a float at +4
//! - 2, a stick with round ends, and 4, one with flat ends: its two ends at +0 and +8, its radius at +4
//! - 3, a box: four of its corners, of which no two share an edge, at +4, +6, +8 and +10

use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::resource::{Resource, Value};
use std::f32::consts::{FRAC_PI_2, TAU};

type Point = [f32; 3];

pub struct Mesh {
    pub positions: Vec<Point>,
    pub triangles: Vec<[u32; 3]>,
}

fn combine(a: Point, b: Point, how: impl Fn(f32, f32) -> f32) -> Point {
    std::array::from_fn(|axis| how(a[axis], b[axis]))
}

/// `from`, moved along `way` as often as `times` says.
fn moved(from: Point, way: Point, times: f32) -> Point {
    combine(from, way, |from, way| from + way * times)
}

fn length(way: Point) -> f32 {
    way.iter().map(|part| part * part).sum::<f32>().sqrt()
}

/// The way across both `a` and `b`, one metre long. None if they go the same way.
fn across(a: Point, b: Point) -> Option<Point> {
    direction(std::array::from_fn(|axis| {
        let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
        a[next] * b[last] - a[last] * b[next]
    }))
}

fn direction(way: Point) -> Option<Point> {
    let length = length(way);
    (length > 1e-6 && length.is_finite()).then(|| way.map(|part| part / length))
}

/// Where a group puts its shapes: what becomes of its three axes and of its middle.
#[derive(Clone, Copy)]
struct Stand {
    axes: [Point; 3],
    middle: Point,
}

impl Stand {
    const STILL: Stand = Stand { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], middle: [0.0; 3] };

    fn turned(&self, way: Point) -> Point {
        std::array::from_fn(|part| (0..3).map(|axis| way[axis] * self.axes[axis][part]).sum())
    }

    fn placed(&self, point: Point) -> Point {
        combine(self.turned(point), self.middle, |turned, middle| turned + middle)
    }

    /// This stand, inside of `outer`.
    fn within(&self, outer: &Stand) -> Stand {
        Stand { axes: self.axes.map(|axis| outer.turned(axis)), middle: outer.placed(self.middle) }
    }
}

impl Value for Stand {
    const SIZE: usize = 64;
    fn read(bytes: &[u8]) -> Stand {
        let [x, y, z, middle] = <[[f32; 4]; 4]>::read(bytes).map(|[x, y, z, _]| [x, y, z]);
        Stand { axes: [x, y, z], middle }
    }
}

impl Mesh {
    /// Adds a round solid: rings of corners around the line from `from` to `to`, each with its distance along the line
    /// and its radius, joined to the next one.
    fn add_round(&mut self, from: Point, to: Point, rings: &[(f32, f32)]) {
        const SIDES: u32 = 12;
        let line = direction(combine(to, from, |to, from| to - from)).unwrap_or([0.0, 0.0, 1.0]);
        let upright = line[2].abs() >= 0.9;
        let right = across(line, if upright { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] }).unwrap_or([1.0, 0.0, 0.0]);
        let front = across(right, line).unwrap_or([0.0, 1.0, 0.0]);
        let first = self.positions.len() as u32;
        for &(along, radius) in rings {
            let middle = moved(from, line, along);
            self.positions.extend((0..SIDES).map(|side| {
                let (sin, cos) = (side as f32 / SIDES as f32 * TAU).sin_cos();
                moved(moved(middle, right, radius * cos), front, radius * sin)
            }));
        }
        for ring in 1..rings.len() as u32 {
            let (below, above) = (first + (ring - 1) * SIDES, first + ring * SIDES);
            for side in 0..SIDES {
                let next = (side + 1) % SIDES;
                self.triangles.extend([[below + side, above + side, above + next], [below + side, above + next, below + next]]);
            }
        }
    }

    /// Adds the box that has `corners`, of which the last three are each two edges away from the first.
    fn add_box(&mut self, corners: [Point; 4]) {
        let [start, a, b, c] = corners;
        // two of the diagonals added, without the third, give an edge twice
        let edge = |one: Point, two: Point, other: Point| -> Point { std::array::from_fn(|axis| (one[axis] + two[axis] - other[axis] - start[axis]) / 2.0) };
        let edges = [edge(b, c, a), edge(a, c, b), edge(a, b, c)];
        let first = self.positions.len() as u32;
        self.positions.extend((0..8).map(|corner| (0..3).fold(start, |place, axis| moved(place, edges[axis], (corner >> axis & 1) as f32))));
        const SIDES: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for [a, b, c, d] in SIDES.map(|side| side.map(|corner| first + corner)) {
            self.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
}

/// The rings of half a ball, from its pole to its widest place. The ball's middle is at `middle` on the line, and the
/// pole `way` from there.
fn half_ball(radius: f32, middle: f32, way: f32) -> [(f32, f32); 4] {
    std::array::from_fn(|ring| {
        let (sin, cos) = (ring as f32 / 3.0 * FRAC_PI_2).sin_cos();
        (middle + way * radius * cos, radius * sin)
    })
}

/// All meshes in a collision file.
pub fn meshes(bytes: &[u8], first: usize) -> Result<Vec<Mesh>> {
    let file = Resource::new(bytes, first);
    let mut meshes = Vec::new();
    let mut shapes = vec![(0, Stand::STILL, 0)];
    while let Some((at, stand, depth)) = shapes.pop() {
        match file.get::<u8>(at + 0x10)? {
            5 => meshes.extend(mesh(&file, at, &stand)?),
            6 => {
                ensure!(depth < 16, "groups in groups without an end");
                let count = file.get::<u16>(at + 0x98)?.into();
                let Some(list) = file.pointer(at + 0x70)? else { continue };
                let stands = match file.pointer(at + 0x78)? {
                    Some(stands) => file.list::<Stand>(stands, count)?,
                    None => vec![Stand::STILL; count],
                };
                // the last one is taken first, so they go in backwards
                let inner = file.pointers(list, count)?.into_iter().zip(stands).rev();
                shapes.extend(inner.filter_map(|(shape, own)| Some((shape?, own.within(&stand), depth + 1))));
            }
            _ => {} // shapes without corners, which the game's map does not have
        }
    }
    Ok(meshes)
}

fn mesh(file: &Resource, at: usize, stand: &Stand) -> Result<Option<Mesh>> {
    let (Some(corners), Some(solids)) = (file.pointer(at + 0xB0)?, file.pointer(at + 0x88)?) else { return Ok(None) };
    let [corner_count, solid_count] = file.get::<[u32; 2]>(at + 0xD0)?.map(|count| count as usize);
    let (scale, middle) = (file.get::<Point>(at + 0x90)?, file.get::<Point>(at + 0xA0)?);
    let place = |corner: [i16; 3]| stand.placed(std::array::from_fn(|axis| f32::from(corner[axis]) * scale[axis] + middle[axis]));
    let positions: Vec<Point> = file.list::<[i16; 3]>(corners, corner_count)?.into_iter().map(place).collect();
    let solids = file.list::<[u8; 16]>(solids, solid_count)?;
    let number = |solid: &[u8; 16], at: usize| u32::from(u16::from_le_bytes([solid[at], solid[at + 1]]) & 0x7FFF);

    let mut mesh = Mesh { positions, triangles: Vec::new() };
    let corner = |solid: &[u8; 16], at: usize, mesh: &Mesh| mesh.positions[..corner_count].get(number(solid, at) as usize).copied().context("a solid with a corner that is not there");
    for solid in solids.iter().filter(|solid| solid[3] == 0) {
        let corners = [4, 6, 8].map(|at| number(solid, at));
        ensure!(corners.iter().all(|&corner| (corner as usize) < corner_count), "a triangle with a corner that is not there");
        mesh.triangles.push(corners);
    }
    for solid in solids.iter().filter(|solid| solid[3] != 0) {
        if solid[3] == 3 {
            let corners = [corner(solid, 4, &mesh)?, corner(solid, 6, &mesh)?, corner(solid, 8, &mesh)?, corner(solid, 10, &mesh)?];
            mesh.add_box(corners);
            continue;
        }
        let from = corner(solid, 0, &mesh);
        let radius = f32::read(&solid[4..8]);
        let to = match solid[3] {
            1 => from.as_ref().ok().copied().context("a ball without a middle"),
            2 | 4 => corner(solid, 8, &mesh),
            kind => bail!("a solid of the unknown kind {kind}"),
        };
        if !(radius > 0.0 && radius <= 1000.0) {
            continue;
        }
        let (from, to) = (from?, to?);
        let long = length(combine(to, from, |to, from| to - from));
        if solid[3] == 4 {
            mesh.add_round(from, to, &[(0.0, 0.0), (0.0, radius), (long, radius), (long, 0.0)]);
        } else {
            let mut rings = half_ball(radius, long, 1.0);
            rings.reverse();
            mesh.add_round(from, to, &[half_ball(radius, 0.0, -1.0), rings].concat());
        }
    }
    Ok(Some(mesh))
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::{floats, shorts, Put};
    use nyxara_formats::world::bound::*;

    /// A group with one mesh, which it turns by 90 degrees and moves: three corners, a triangle and a ball.
    #[test]
    fn a_mesh_in_a_group_reads() {
        const MESH: usize = 0x200;
        let mut file = vec![0; 0x400];
        file[0x10] = 6;
        file.put_address(0x70, 0x100);
        file.put_address(0x78, 0x108);
        file.put(0x98, shorts(&[1]));
        file.put_address(0x100, MESH);
        file.put(0x108, floats(&[0.0, 1.0, 0.0, 9.0, -1.0, 0.0, 0.0, 9.0, 0.0, 0.0, 1.0, 9.0, 100.0, 200.0, 300.0, 9.0]));
        file[MESH + 0x10] = 5;
        file.put_address(MESH + 0x88, 0x320);
        file.put(MESH + 0x90, floats(&[0.5, 0.5, 0.5]));
        file.put(MESH + 0xA0, floats(&[1.0, 0.0, 0.0]));
        file.put_address(MESH + 0xB0, 0x300);
        file.put(MESH + 0xD0, [3, 0, 0, 0, 2]);
        file.put(0x300, shorts(&[2, 4, 6, -2, 0, 0, 0, 2, 0]));
        file.put(0x320, shorts(&[1, 0x100, 0, 0x3F80]));
        file.put(0x330, shorts(&[0, 0, 0, i16::MIN + 1, 2]));

        let mesh = &meshes(&file, 0x400).unwrap()[0];
        assert_eq!(mesh.positions[..3], [[98.0, 202.0, 303.0], [100.0, 200.0, 300.0], [99.0, 201.0, 300.0]]);
        assert_eq!((mesh.triangles[0], mesh.triangles.len(), mesh.positions.len()), ([0, 1, 2], 1 + 7 * 24, 3 + 8 * 12));
        assert!(mesh.positions[3..].iter().all(|corner| (length(moved(*corner, mesh.positions[1], -1.0)) - 1.0).abs() < 1e-4));

        file.put(0x338, shorts(&[3]));
        assert!(meshes(&file, 0x400).is_err());
        file.put_address(0x100, 0); // a group in itself
        assert!(meshes(&file, 0x400).is_err());
    }

    #[test]
    fn a_box_has_eight_corners() {
        let mut mesh = Mesh { positions: Vec::new(), triangles: Vec::new() };
        mesh.add_box([[0.0, 0.0, 0.0], [0.0, 1.0, 2.0], [3.0, 0.0, 2.0], [3.0, 1.0, 0.0]]);
        assert_eq!((mesh.positions.len(), mesh.triangles.len()), (8, 12));
        for corner in 0..8 {
            assert!(mesh.positions.contains(&[[0.0, 3.0][corner & 1], [0.0, 1.0][corner >> 1 & 1], [0.0, 2.0][corner >> 2]]));
        }
    }

    /// The collision of one map square: every corner is in the box that the file gives (+0x20 its top, +0x30 its bottom).
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=... cargo test --release -- --ignored"]
    fn a_real_square_reads() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let archive = ctx.open_archive(&folder.join("levels.rpf/levels/americas/map/terrain/n05_w09_n08_w12/n05_w12.rpf").to_string_lossy()).unwrap();
        let mut triangles = 0;
        for entry in archive.entries.iter().filter(|entry| entry.kind == Some(6)) {
            let bytes = archive.read(&ctx.exe, entry).unwrap();
            let file = Resource::new(&bytes, entry.first as usize);
            let (top, bottom) = (file.get::<Point>(0x20).unwrap(), file.get::<Point>(0x30).unwrap());
            for mesh in meshes(&bytes, file.first).unwrap() {
                triangles += mesh.triangles.len();
                assert!(mesh.positions.iter().all(|corner| (0..3).all(|axis| (bottom[axis] - 0.01..=top[axis] + 0.01).contains(&corner[axis]))));
            }
        }
        assert_eq!(triangles, 627_441);
    }
}
