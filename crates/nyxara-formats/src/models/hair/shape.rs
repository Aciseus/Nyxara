//! What a single hair does besides following its guides: it is a little shorter than they are, it waves and curls, and in some
//! pieces, such as locks and tight coils, it has a drawn shape of its own.
//!
//! A file says that in four places. `d` is the file, `t` its table (see `hair.rs`), and all fractions are half floats:
//! - `t` +0x60: how much the lengths differ, and the least that is left of a hair.
//! - `d` +0xF8: six numbers for waves: one that nothing reads, where they begin (metres from the root), how far noise and how
//!   far curls lead away from the line (metres), and how often the noise and how often the curls turn on a metre of hair.
//! - `d` +0xF0: how wide a hair is (metres), and `d` +0x110 how much of that is left on 16 steps from root to tip, of 255.
//! - list 8: drawn shapes, `d` +0x131 of them with `d` +0x130 steps each: the least and the most of x and y, then a word for each
//!   step with x and y (10 bits each) and how far along the hair it is (12 bits). List 9 has four angles for each guide by which
//!   the shapes turn around the hair on their way up, list 10 four limits that say which shape a hair gets.

use nyxara_core::resource::value;
use nyxara_formats::models::hair::{cross, dot, sub, unit, Chance};

fn half(d: &[u8], at: usize) -> Option<f32> {
    value::<u16>(d, at).map(|bits| half::f16::from_bits(bits).to_f32()).filter(|number| number.is_finite())
}

/// A half float that has to be from 0 to `most`; 0 if it is anything else.
fn below(d: &[u8], at: usize, most: f32) -> f32 {
    half(d, at).filter(|number| (0.0..=most).contains(number)).unwrap_or(0.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Waves {
    /// Where they are at their full size, in metres from the root. They begin on half the way there.
    pub full: f32,
    pub noise: f32,
    pub curl: f32,
    pub noise_turns: f32,
    pub curl_turns: f32,
}

impl Waves {
    fn read(d: &[u8]) -> Waves {
        let at = |number: usize, most: f32| below(d, 0xF8 + 2 * number, most);
        Waves { full: at(1, 5.0), noise: at(2, 0.2), curl: at(3, 0.2), noise_turns: at(4, 5000.0), curl_turns: at(5, 5000.0) }
    }

    fn has_noise(&self) -> bool {
        self.noise > 0.0 && self.noise_turns > 0.0
    }

    fn has_curls(&self) -> bool {
        self.curl > 0.0 && self.curl_turns > 0.0
    }

    /// How often a hair of this length changes its direction because of them.
    fn bends(&self, long: f32) -> f32 {
        let noise = if self.has_noise() { 4.0 * self.noise_turns * long } else { 0.0 };
        let curls = if self.has_curls() { 7.0 * self.curl_turns * long } else { 0.0 };
        noise.max(curls)
    }

    /// How far a hair is beside its line at `far` metres from its root. `seed` and `phase` are the hair's own.
    fn beside(&self, far: f32, seed: u32, phase: f32) -> [f32; 2] {
        let mut off = [0.0; 2];
        if self.has_noise() {
            // a hair leans to another side at each step, and goes over from one to the next evenly
            let at = 4.0 * far * self.noise_turns;
            let (step, part) = (at as u32, at.fract());
            let lean = |step: u32| {
                let mut luck = Chance(seed.wrapping_add(step).wrapping_mul(0x9E37_79B1) | 1);
                (luck.next(), luck.next());
                [luck.next() * 2.0 - 1.0, luck.next() * 2.0 - 1.0]
            };
            let (from, to) = (lean(step), lean(step + 1));
            off = [0, 1].map(|k| (from[k] + (to[k] - from[k]) * part) * self.noise);
        }
        if self.has_curls() {
            let (sin, cos) = ((self.curl_turns * far + phase).fract() * std::f32::consts::TAU).sin_cos();
            off = [off[0] + sin * self.curl, off[1] + cos * self.curl];
        }
        let much = if self.full > 0.0 { (2.0 * far / self.full - 1.0).clamp(0.0, 1.0) } else { 1.0 };
        off.map(|v| v * much)
    }
}

/// One drawn shape: x and y beside the hair in metres, and how far along it, from 0 to 1.
type Drawn = Vec<[f32; 3]>;

#[derive(Default)]
pub struct Shape {
    /// How much the lengths of the hairs differ, and the least that is left of one.
    pub lengths: [f32; 2],
    pub waves: Waves,
    /// How wide a hair is in metres, 0 if the file does not say.
    pub wide: f32,
    /// How much of that is left on the way to the tip. Empty if the file does not say.
    pub taper: Vec<f32>,
    drawn: Vec<Drawn>,
    turns: Vec<[u8; 4]>,
    limits: Vec<[u8; 4]>,
}

impl Shape {
    /// `list` gives the bytes of one of the table's lists, None if there is no such list.
    pub fn read(d: &[u8], t: usize, guides: usize, list: impl Fn(usize, usize) -> Option<Vec<u8>>) -> Shape {
        let four = |number: usize| -> Vec<[u8; 4]> { list(number, 4 * guides).map_or(Vec::new(), |bytes| bytes.as_chunks::<4>().0.to_vec()) };
        let [steps, shapes] = [0x130, 0x131].map(|at| d.get(at).copied().unwrap_or(0) as usize);
        let size = 8 + 4 * steps;
        let drawn = if steps < 2 || shapes == 0 { None } else { list(8, size * shapes) }.map_or(Vec::new(), |bytes| bytes.chunks_exact(size).filter_map(drawn).collect());
        let taper = d.get(0x110..0x120).filter(|steps| steps.iter().any(|step| *step != 0)).map_or(Vec::new(), |steps| steps.iter().map(|step| f32::from(*step) / 255.0).collect());
        Shape { lengths: [below(d, t + 0x60, 1.0), below(d, t + 0x62, 1.0)], waves: Waves::read(d), wide: below(d, 0xF0, 0.01), taper, drawn, turns: four(9), limits: four(10) }
    }

    /// How wide a hair still is at `along`, from 0 at the root to 1 at the tip, as a part of its full width.
    pub fn left(&self, along: f32) -> f32 {
        let Some(last) = self.taper.len().checked_sub(1) else { return 1.0 - 0.8 * along * along };
        let at = along.clamp(0.0, 1.0) * last as f32;
        let (step, part) = ((at as usize).min(last - 1), at - (at as usize).min(last - 1) as f32);
        self.taper[step] + (self.taper[step + 1] - self.taper[step]) * part
    }

    /// Whether a hair is just the line between its guides, only shorter.
    pub fn is_plain(&self) -> bool {
        self.drawn.is_empty() && !self.waves.has_noise() && !self.waves.has_curls()
    }

    /// How many points a hair of this length needs so that one sees how it bends.
    pub fn points(&self, long: f32, usual: usize) -> usize {
        let drawn = if self.drawn.is_empty() { 0 } else { self.drawn[0].len() };
        (self.waves.bends(long).ceil() as usize + 1).clamp(usual, 40.max(usual)).max(drawn.min(40))
    }

    /// Cuts a hair off where its own length ends, and lays it in its waves and its shape. `own` is the guide it belongs to, `up` the
    /// way out of the skin, `usual` how many points a hair of this length has without waves.
    pub fn lay(&self, line: &[[f32; 3]], usual: usize, own: usize, up: [f32; 3], luck: &mut Chance) -> Vec<[f32; 3]> {
        let whole = length(line);
        let part = 1.0 - self.lengths[0] * (1.0 - self.lengths[1]) * (1.0 - luck.next());
        let (which, phase, seed) = (luck.next(), luck.next(), (luck.next() * 16_777_216.0) as u32);
        let count = self.points(whole * part, usual);
        let mut line = spread(line, count, part);
        if whole < 1e-6 || self.is_plain() { return line; }
        let first = line.windows(2).map(|pair| sub(pair[1], pair[0])).find(|step| dot(*step, *step) > 1e-14).unwrap_or(up);
        // a way across the hair that is the same for all of its neighbours
        let axis = Some(cross(up, first)).filter(|axis| dot(*axis, *axis) > 1e-14).unwrap_or_else(|| cross(first, if first[2].abs() < first[0].abs() { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
        let limits = self.limits.get(own).map_or([64, 128, 191], |limits| [limits[0], limits[1], limits[2]]);
        let number = if self.limits.is_empty() { (which * self.drawn.len() as f32) as usize } else { limits.iter().filter(|limit| which * 255.0 >= f32::from(**limit)).count() };
        if let Some(drawn) = self.drawn.get(number.min(self.drawn.len().max(1) - 1)) {
            line = self.follow(&line, drawn, axis, own);
        }
        if self.waves.has_noise() || self.waves.has_curls() {
            let straight = line.clone();
            let mut far = 0.0;
            for at in 0..line.len() {
                if at > 0 { let step = sub(straight[at], straight[at - 1]); far += dot(step, step).sqrt(); }
                let [x, y] = across(&straight, at, axis);
                let off = self.waves.beside(far, seed, phase);
                line[at] = [0, 1, 2].map(|k| straight[at][k] + x[k] * off[0] + y[k] * off[1]);
            }
        }
        line
    }

    /// Lays a hair in one of the drawn shapes. Some go back a piece on their way: coils do.
    fn follow(&self, line: &[[f32; 3]], drawn: &Drawn, axis: [f32; 3], own: usize) -> Vec<[f32; 3]> {
        let turns = self.turns.get(own).map(|turns| turns.map(|turn| f32::from(turn) / 255.0 * std::f32::consts::TAU - std::f32::consts::PI));
        let last = line.len() - 1;
        (0..=last).map(|number| {
            let along = number as f32 / last as f32;
            let at = along * (drawn.len() - 1) as f32;
            let (step, part) = ((at as usize).min(drawn.len() - 2), at - (at as usize).min(drawn.len() - 2) as f32);
            let [off_x, off_y, far] = [0, 1, 2].map(|k| drawn[step][k] + (drawn[step + 1][k] - drawn[step][k]) * part);
            let place = far.clamp(0.0, 1.0) * last as f32;
            let (before, part) = ((place as usize).min(last - 1), place - (place as usize).min(last - 1) as f32);
            let on = [0, 1, 2].map(|k| line[before][k] + (line[before + 1][k] - line[before][k]) * part);
            let [x, y] = across(line, before, axis);
            let turn = turns.map_or(0.0, |turns| {
                let at = along * 3.0;
                let (step, part) = ((at as usize).min(2), at - (at as usize).min(2) as f32);
                turns[step] + (turns[step + 1] - turns[step]) * part
            });
            let (sin, cos) = turn.sin_cos();
            [0, 1, 2].map(|k| on[k] + (x[k] * cos + y[k] * sin) * off_x + (y[k] * cos - x[k] * sin) * off_y)
        }).collect()
    }
}

fn drawn(bytes: &[u8]) -> Option<Drawn> {
    let [low_x, low_y, high_x, high_y] = [half(bytes, 0)?, half(bytes, 2)?, half(bytes, 4)?, half(bytes, 6)?];
    // none is further from its hair than this
    if [low_x, low_y, high_x, high_y].iter().any(|v| v.abs() > 0.5) { return None; }
    Some(bytes[8..].as_chunks::<4>().0.iter().map(|word| {
        let word = u32::from_le_bytes(*word);
        let part = |shift: u32, bits: u32| (word >> shift & ((1 << bits) - 1)) as f32 / ((1u32 << bits) - 1) as f32;
        [low_x + (high_x - low_x) * part(0, 10), low_y + (high_y - low_y) * part(10, 10), part(20, 12)]
    }).collect())
}

/// Two ways across a line at one of its points, square to each other. The first is the nearest to `axis`.
fn across(line: &[[f32; 3]], at: usize, axis: [f32; 3]) -> [[f32; 3]; 2] {
    let along = unit(sub(line[(at + 1).min(line.len() - 1)], line[at.saturating_sub(1)]));
    let much = dot(axis, along);
    let x = unit([0, 1, 2].map(|k| axis[k] - along[k] * much));
    [x, cross(along, x)]
}

pub fn length(line: &[[f32; 3]]) -> f32 {
    line.windows(2).map(|pair| { let step = sub(pair[1], pair[0]); dot(step, step).sqrt() }).sum()
}

/// `count` points at the same distances along a line, up to `part` of its length.
pub fn spread(line: &[[f32; 3]], count: usize, part: f32) -> Vec<[f32; 3]> {
    let (count, whole) = (count.max(2), length(line) * part);
    let (mut step, mut before) = (0, 0.0);
    let mut out = Vec::with_capacity(count);
    for number in 0..count {
        let wanted = whole * number as f32 / (count - 1) as f32;
        loop {
            let way = sub(line[step + 1], line[step]);
            let long = dot(way, way).sqrt();
            if wanted <= before + long || step + 2 >= line.len() {
                let part = if long > 0.0 { ((wanted - before) / long).clamp(0.0, 1.0) } else { 0.0 };
                out.push([0, 1, 2].map(|k| line[step][k] + way[k] * part));
                break;
            }
            before += long;
            step += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use nyxara_formats::models::hair::shape::*;

    const UP: [[f32; 3]; 3] = [[0.0; 3], [0.0, 0.0, 0.1], [0.0, 0.0, 0.2]];

    fn half_bytes(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| half::f16::from_f32(*number).to_le_bytes()).collect()
    }

    #[test]
    fn a_line_in_even_steps() {
        let line = spread(&[[0.0; 3], [0.0, 0.0, 0.1], [0.0, 0.0, 0.4]], 5, 0.5);
        assert_eq!(line.len(), 5);
        assert!(line.iter().enumerate().all(|(i, p)| (p[2] - 0.05 * i as f32).abs() < 1e-6), "{line:?}");
        assert_eq!(spread(&[[1.0; 3]; 3], 4, 1.0), [[1.0; 3]; 4], "a hair without a length");
    }

    #[test]
    fn hairs_are_as_long_as_the_file_says() {
        let shape = Shape { lengths: [1.0, 0.5], ..Default::default() };
        let mut luck = Chance(77);
        let all: Vec<f32> = (0..200).map(|_| length(&shape.lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut luck))).collect();
        let (least, most) = all.iter().fold((f32::MAX, 0f32), |ends, long| (ends.0.min(*long), ends.1.max(*long)));
        assert!((0.1..0.11).contains(&least) && (0.19..=0.2001).contains(&most), "{least} {most}");
        assert!(shape.is_plain() && (length(&Shape::default().lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut luck)) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn curls_go_round_the_line_and_begin_above_the_root() {
        let waves = Waves { full: 0.04, curl: 0.003, curl_turns: 20.0, ..Default::default() };
        let shape = Shape { waves, ..Default::default() };
        let line = shape.lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut Chance(5));
        assert!(line.len() > 25, "four turns need many points: {}", line.len());
        assert_eq!(line[0], [0.0; 3]);
        let beside: Vec<f32> = line.iter().map(|p| p[0].hypot(p[1])).collect();
        assert!(line.iter().zip(&beside).filter(|(p, _)| p[2] > 0.041).all(|(_, far)| (far - 0.003).abs() < 1e-5), "{beside:?}");
        // it comes by on all four sides
        assert!([[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().all(|side| line.iter().any(|p| p[0] * side[0] + p[1] * side[1] > 0.002)));
        // noise stays within its size and differs from hair to hair
        let shape = Shape { waves: Waves { noise: 0.002, noise_turns: 10.0, ..Default::default() }, ..Default::default() };
        let mut luck = Chance(9);
        let (a, b) = (shape.lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut luck), shape.lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut luck));
        assert!(a != b && a.iter().chain(&b).all(|p| p[0].abs() <= 0.0021 * 1.5 && p[1].abs() <= 0.0021 * 1.5));
    }

    #[test]
    fn a_file_says_how_its_hairs_are() {
        let mut d = vec![0u8; 0x400];
        d[0xF0..0xF2].copy_from_slice(&half_bytes(&[0.0004]));
        d[0xF8..0x104].copy_from_slice(&half_bytes(&[9.0, 0.04, 0.001, 0.002, 30.0, 12.0]));
        d[0x110..0x120].copy_from_slice(&std::array::from_fn::<u8, 16, _>(|step| 255 - 15 * step as u8));
        (d[0x130], d[0x131]) = (3, 1);
        d[0x260..0x264].copy_from_slice(&half_bytes(&[0.5, 0.75]));
        // out to one side by a centimetre in the middle, and back
        let mut own = half_bytes(&[0.0, 0.0, 0.01, 0.01]);
        own.extend([0u32, 1023 | 2048 << 20, 4095 << 20].iter().flat_map(|word| word.to_le_bytes()));
        let shape = Shape::read(&d, 0x200, 1, |number, bytes| (number == 8).then(|| own[..bytes].to_vec()));
        assert_eq!(shape.lengths, [0.5, 0.75]);
        assert!((shape.wide - 0.0004).abs() < 1e-6 && shape.left(0.0) == 1.0 && (shape.left(1.0) - 30.0 / 255.0).abs() < 1e-6);
        assert!((shape.waves.curl_turns - 12.0).abs() < 1e-6 && (shape.waves.noise - 0.001).abs() < 1e-5);
        let still = Shape { waves: Waves::default(), lengths: [0.0; 2], ..shape };
        let line = still.lay(&UP, 3, 0, [0.0, 0.0, 1.0], &mut Chance(3));
        let middle = line[line.len() / 2];
        assert!((middle[0].hypot(middle[1]) - 0.01).abs() < 2e-4 && (middle[2] - 0.1).abs() < 1e-3, "{line:?}");
        assert!(line.last().unwrap()[0].abs() < 1e-6);
        // numbers that make no sense are none
        d[0xF8..0x104].copy_from_slice(&half_bytes(&[0.0, 0.0, 40.0, -3.0, 30.0, f32::NAN]));
        assert_eq!(Waves::read(&d), Waves { noise_turns: 30.0, ..Default::default() });
        assert_eq!(Waves::read(&d[..0x90]), Waves::default());
    }
}
