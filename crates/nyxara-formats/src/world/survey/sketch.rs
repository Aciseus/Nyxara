//! Simple solids for what has a place in the world but no model: boxes, balls, rods, bands along a line, areas with a height.
//! Each is added to a part, and a part has one colour.

use nyxara_formats::shapes::{self, Part};
use std::collections::BTreeMap;

type Point = [f32; 3];

fn add(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|k| a[k] + b[k])
}

fn minus(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn times(a: Point, by: f32) -> Point {
    a.map(|number| number * by)
}

fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// With length 1; `other` where there is no direction.
fn unit(a: Point, other: Point) -> Point {
    let long = a.iter().map(|number| number * number).sum::<f32>().sqrt();
    if long > 1e-6 { times(a, 1.0 / long) } else { other }
}

/// Where the three axes go when something is turned about x, then y, then z.
pub fn turned([x, y, z]: Point) -> [Point; 3] {
    let ([a, d], [b, e], [c, f]) = ([x.sin(), x.cos()], [y.sin(), y.cos()], [z.sin(), z.cos()]);
    [[e * f, e * c, -b], [a * b * f - d * c, a * b * c + d * f, a * e], [d * b * f + a * c, d * b * c - a * f, d * e]]
}

/// The same for a turn with four numbers.
pub fn spun([x, y, z, w]: [f32; 4]) -> [Point; 3] {
    let long = (x * x + y * y + z * z + w * w).sqrt();
    if long < 1e-6 { return turned([0.0; 3]); }
    let [x, y, z, w] = [x, y, z, w].map(|number| number / long);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

#[derive(Default)]
struct Solid {
    positions: Vec<Point>,
    indices: Vec<u32>,
}

/// The parts by their names.
#[derive(Default)]
pub struct Sketch(BTreeMap<String, Solid>);

impl Sketch {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Triangles as they are. One that is not in the world (a number that is none) is left out with all that belongs to it.
    pub fn mesh(&mut self, part: &str, positions: &[Point], triangles: &[[u32; 3]]) {
        if triangles.is_empty() || positions.iter().flatten().any(|number| !number.is_finite()) || triangles.iter().flatten().any(|corner| *corner as usize >= positions.len()) { return; }
        let solid = self.0.entry(part.to_string()).or_default();
        let from = solid.positions.len() as u32;
        solid.positions.extend(positions);
        solid.indices.extend(triangles.iter().flatten().map(|corner| from + corner));
    }

    /// `axes` go from the middle to the sides.
    pub fn block(&mut self, part: &str, middle: Point, axes: [Point; 3]) {
        const SIDES: [[u32; 3]; 12] = [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
        let corner = |number: usize| (0..3).fold(middle, |at, k| add(at, times(axes[k], if number >> k & 1 == 1 { 1.0 } else { -1.0 })));
        self.mesh(part, &std::array::from_fn::<Point, 8, _>(corner), &SIDES);
    }

    /// A box with these half sides, turned like `axes`.
    pub fn turned_block(&mut self, part: &str, middle: Point, axes: [Point; 3], half: Point) {
        self.block(part, middle, [0, 1, 2].map(|k| times(axes[k], half[k].abs())));
    }

    /// A ball, or what becomes of one with three different `axes`.
    pub fn ball(&mut self, part: &str, middle: Point, axes: [Point; 3]) {
        const ROUND: usize = 12;
        const RINGS: usize = 5;
        let mut points = vec![add(middle, times(axes[2], -1.0))];
        for ring in 1..=RINGS {
            let up = std::f32::consts::PI * (ring as f32 / (RINGS + 1) as f32 - 0.5);
            for step in 0..ROUND {
                let around = std::f32::consts::TAU * step as f32 / ROUND as f32;
                let to = [up.cos() * around.cos(), up.cos() * around.sin(), up.sin()];
                points.push((0..3).fold(middle, |at, k| add(at, times(axes[k], to[k]))));
            }
        }
        points.push(add(middle, axes[2]));
        self.rings(part, &points, ROUND, RINGS);
    }

    /// A first point, rings of `round` points and a last one.
    fn rings(&mut self, part: &str, points: &[Point], round: usize, rings: usize) {
        let at = |ring: usize, step: usize| (1 + ring * round + step % round) as u32;
        let last = points.len() as u32 - 1;
        let mut triangles = Vec::new();
        for step in 0..round {
            triangles.push([0, at(0, step + 1), at(0, step)]);
            for ring in 1..rings {
                let [a, b, c, d] = [at(ring - 1, step), at(ring - 1, step + 1), at(ring, step), at(ring, step + 1)];
                triangles.extend([[a, b, c], [b, d, c]]);
            }
            triangles.push([at(rings - 1, step), at(rings - 1, step + 1), last]);
        }
        self.mesh(part, points, &triangles);
    }

    pub fn rod(&mut self, part: &str, from: Point, to: Point, radius: f32) {
        const ROUND: usize = 12;
        let along = unit(minus(to, from), [0.0, 0.0, 1.0]);
        let side = unit(cross(along, if along[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }), [1.0, 0.0, 0.0]);
        let other = cross(along, side);
        let ring = |middle: Point| (0..ROUND).map(move |step| {
            let around = std::f32::consts::TAU * step as f32 / ROUND as f32;
            add(middle, add(times(side, radius * around.cos()), times(other, radius * around.sin())))
        });
        let points: Vec<Point> = std::iter::once(from).chain(ring(from)).chain(ring(to)).chain([to]).collect();
        self.rings(part, &points, ROUND, 2);
    }

    /// A flat band along a line: how far it goes to the left and to the right, for each point.
    pub fn band(&mut self, part: &str, line: &[Point], sides: impl Fn(usize) -> [f32; 2]) {
        let mut points = Vec::with_capacity(2 * line.len());
        for (number, point) in line.iter().enumerate() {
            let (before, after) = (line[number.saturating_sub(1)], line[(number + 1).min(line.len() - 1)]);
            let [x, y, _] = unit([after[0] - before[0], after[1] - before[1], 0.0], [0.0, 1.0, 0.0]);
            let [left, right] = sides(number);
            points.extend([[point[0] - y * left, point[1] + x * left, point[2]], [point[0] + y * right, point[1] - x * right, point[2]]]);
        }
        self.between(part, &points);
    }

    /// A band whose left and right points are given in turn.
    pub fn between(&mut self, part: &str, points: &[Point]) {
        let triangles: Vec<[u32; 3]> = (0..(points.len() / 2).saturating_sub(1) as u32).flat_map(|n| [[2 * n, 2 * n + 1, 2 * n + 2], [2 * n + 1, 2 * n + 3, 2 * n + 2]]).collect();
        self.mesh(part, points, &triangles);
    }

    /// The area inside of `corners` between two heights.
    pub fn area(&mut self, part: &str, corners: &[[f32; 2]], low: f32, high: f32) {
        let mut corners = corners.to_vec();
        corners.dedup();
        if corners.len() > 1 && corners.first() == corners.last() { corners.pop(); }
        if corners.len() < 3 || corners.iter().flatten().any(|number| !number.is_finite()) { return; }
        if size(&corners) < 0.0 { corners.reverse(); }
        let count = corners.len() as u32;
        let points: Vec<Point> = [low, high].iter().flat_map(|height| corners.iter().map(move |corner| [corner[0], corner[1], *height])).collect();
        let mut triangles = Vec::new();
        for [a, b, c] in cut(&corners) { triangles.extend([[a, c, b], [a + count, b + count, c + count]]); }
        for a in 0..count {
            let b = (a + 1) % count;
            triangles.extend([[a, b, a + count], [b, b + count, a + count]]);
        }
        self.mesh(part, &points, &triangles);
    }

    /// A sign that shows where something is and which way it looks: an arrow head on its point. `turn` counts from north, against
    /// the clock.
    pub fn mark(&mut self, part: &str, place: Point, turn: f32, size: f32) {
        let ([x, y], up) = ([-turn.sin(), turn.cos()], [place[0], place[1], place[2] + size]);
        let to = |ahead: f32, right: f32| [up[0] + size * (ahead * x + right * y), up[1] + size * (ahead * y - right * x), up[2]];
        self.mesh(part, &[place, to(1.0, 0.0), to(-0.6, 0.5), to(-0.6, -0.5)], &[[1, 3, 2], [0, 1, 2], [0, 2, 3], [0, 3, 1]]);
    }

    pub fn join(&mut self, other: Sketch) {
        for (name, solid) in other.0 {
            let own = self.0.entry(name).or_default();
            let from = own.positions.len() as u32;
            own.positions.extend(solid.positions);
            own.indices.extend(solid.indices.iter().map(|corner| from + corner));
        }
    }

    /// The parts, each with a colour of its own.
    pub fn parts(self) -> Vec<Part> {
        self.0.into_iter().enumerate().map(|(number, (name, solid))| Part { colour: shapes::palette(number), indices: solid.indices, positions: solid.positions, name }).collect()
    }
}

/// Twice what an outline goes around: less than 0 if it goes with the clock.
fn size(corners: &[[f32; 2]]) -> f32 {
    // far from the middle of the map the products are too long for the numbers
    let first = corners[0];
    let near = |corner: [f32; 2]| [corner[0] - first[0], corner[1] - first[1]];
    corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| (near(*a), near(*b))).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

/// The triangles of an outline that goes against the clock: always the next corner with nothing else in it is cut off.
fn cut(corners: &[[f32; 2]]) -> Vec<[u32; 3]> {
    let side = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [a, b, c].map(|corner| corners[corner]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut left: Vec<usize> = (0..corners.len()).collect();
    let mut triangles = Vec::new();
    while left.len() > 3 {
        let count = left.len();
        let ear = (0..count).find(|&n| {
            let [a, b, c] = [left[(n + count - 1) % count], left[n], left[(n + 1) % count]];
            side(a, b, c) > 0.0 && left.iter().all(|&other| [a, b, c].contains(&other) || side(a, b, other) < 0.0 || side(b, c, other) < 0.0 || side(c, a, other) < 0.0)
        });
        // an outline that crosses itself has none: what is left becomes a fan
        let Some(n) = ear else { break };
        triangles.push([left[(n + count - 1) % count], left[n], left[(n + 1) % count]].map(|corner| corner as u32));
        left.remove(n);
    }
    triangles.extend((1..left.len() - 1).map(|n| [left[0], left[n], left[n + 1]].map(|corner| corner as u32)));
    triangles
}

#[cfg(test)]
mod tests {
    use nyxara_formats::world::survey::sketch::*;

    /// How much is inside of a part, and whether all its sides look outwards.
    fn volume(sketch: Sketch) -> f32 {
        let part = sketch.parts().pop().unwrap();
        let corner = |at: u32| part.positions[at as usize];
        part.indices.chunks_exact(3).map(|t| { let [a, b, c] = [corner(t[0]), corner(t[1]), corner(t[2])]; let n = cross(b, c); (0..3).map(|k| a[k] * n[k]).sum::<f32>() / 6.0 }).sum()
    }

    fn drawn(draw: impl Fn(&mut Sketch)) -> Sketch {
        let mut sketch = Sketch::default();
        draw(&mut sketch);
        sketch
    }

    #[test]
    fn solids_are_closed_and_have_their_size() {
        let straight = turned([0.0; 3]);
        assert!((volume(drawn(|s| s.turned_block("a", [5.0, 1.0, 2.0], turned([0.3, 1.0, -2.0]), [1.0, 2.0, 3.0]))) - 48.0).abs() < 0.01);
        let ball = volume(drawn(|s| s.ball("a", [1.0, 0.0, 0.0], straight.map(|axis| times(axis, 2.0)))));
        assert!(ball > 26.0 && ball < 33.6, "{ball}");
        let rod = volume(drawn(|s| s.rod("a", [0.0; 3], [0.0, 3.0, 4.0], 1.0)));
        assert!((rod - 15.0).abs() < 0.1, "{rod}");
        // an L, once in each direction
        let mut corners = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        for _ in 0..2 {
            assert!((volume(drawn(|s| s.area("a", &corners, -1.0, 1.0))) - 8.0).abs() < 1e-3);
            corners.reverse();
        }
        assert!(volume(drawn(|s| s.mark("a", [0.0; 3], 0.0, 1.0))) > 0.1);
    }

    #[test]
    fn turns() {
        let near = |a: Point, b: Point| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        let quarter = std::f32::consts::FRAC_PI_2;
        assert!(near(turned([0.0, 0.0, quarter])[0], [0.0, 1.0, 0.0]) && near(turned([quarter, 0.0, 0.0])[1], [0.0, 0.0, 1.0]) && near(turned([0.0, quarter, 0.0])[2], [1.0, 0.0, 0.0]));
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!((0..3).all(|axis| near(spun([0.0, 0.0, half, half])[axis], turned([0.0, 0.0, quarter])[axis])));
    }

    #[test]
    fn bands_and_what_is_not_in_the_world() {
        let road = drawn(|s| s.band("road", &[[0.0; 3], [0.0, 10.0, 0.0]], |_| [1.0, 3.0])).parts().pop().unwrap();
        assert_eq!((road.positions[0], road.positions[1], road.indices.len()), ([-1.0, 0.0, 0.0], [3.0, 0.0, 0.0], 6), "left and right of somebody who goes north");
        assert!(drawn(|s| { s.block("a", [f32::NAN; 3], [[1.0; 3]; 3]); s.area("a", &[[0.0, 0.0], [1.0, 0.0]], 0.0, 1.0); s.band("a", &[[0.0; 3]], |_| [1.0, 1.0]) }).is_empty());
        let both = { let mut a = drawn(|s| s.block("a", [0.0; 3], turned([0.0; 3]))); a.join(drawn(|s| s.block("a", [9.0; 3], turned([0.0; 3])))); a.parts() };
        assert_eq!((both.len(), both[0].positions.len(), both[0].indices.iter().max()), (1, 16, Some(&15)));
    }
}
