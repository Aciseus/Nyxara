//! Puts rims and tyres on a vehicle: how large they are, how they are turned, and where they go. The sizes are worked out
//! like the game does it, from the vehicle's collision shapes and from the changes that its recipe makes.

use nyxara_core::hash::joaat;
use nyxara_core::resource::Resource;
use nyxara_formats::model::vertices::{bounds, unit};
use nyxara_formats::model::{Bone, Drawable, Geometry};
use nyxara_formats::models::vehicle::recipe::{Change, Part, Recipe};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axle {
    Front,
    Middle,
    Back,
}

/// The bones that wheels hang on. The game's list has more than those with a known name.
const FRONT: [&str; 2] = ["wheel_lf", "wheel_rf"];
const MIDDLE: [&str; 6] = ["wheel_lm1", "wheel_rm1", "wheel_lm2", "wheel_rm2", "wheel_lm3", "wheel_rm3"];
const BACK: [&str; 2] = ["wheel_lr", "wheel_rr"];
const MORE_FRONT: [u32; 2] = [0x88B5_E8A1, 0xA958_D516];
const MORE_MIDDLE: [u32; 6] = [0xB4E5_50F6, 0xEE7A_EA12, 0xDC01_9F9E, 0xFC09_D10A, 0xDEED_17E0, 0x9F17_0E47];
const MORE_BACK: [u32; 4] = [0x8E1F_D1C6, 0xBB2C_A178, 0x3A62_9B75, 0x931B_A397];

/// The bones of a tyre's model that its inner edge follows. It has to stay on the rim, whatever size the tyre has.
const EDGE: [u32; 2] = [0xE11E_B2E5, 0xEB2B_8E36];

impl Axle {
    /// The axle of a wheel's bone; None if the bone is of something else.
    pub fn of(bone: u32) -> Option<Axle> {
        let is_in = |names: &[&str], more: &[u32]| more.contains(&bone) || names.iter().any(|name| joaat(name) == bone);
        match () {
            _ if is_in(&FRONT, &MORE_FRONT) => Some(Axle::Front),
            _ if is_in(&MIDDLE, &MORE_MIDDLE) => Some(Axle::Middle),
            _ if is_in(&BACK, &MORE_BACK) => Some(Axle::Back),
            _ => None,
        }
    }

    fn has(self, change: &Change) -> bool {
        change.axle == 3 || change.axle == self as u32
    }
}

/// The sizes of a wheel in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wheel {
    rim: f32,
    tyre: f32,
    width: f32,
    rim_width: f32,
}

impl Wheel {
    /// `radius` and `half_width` are those of the wheel's collision shape, `rim` is the radius of the vehicle's own rim.
    /// None if there is a change for a single wheel, as it is not known which one is meant, or if a size is missing.
    fn new(rim: f32, radius: f32, half_width: f32, changes: &[Change], axle: Axle) -> Option<Wheel> {
        if changes.iter().any(|change| change.wheel != 0) {
            return None;
        }
        let mut wheel = Wheel { rim, tyre: radius, width: 2.0 * half_width, rim_width: 2.0 * half_width };
        let (mut share, mut more_share) = (0.0, 0.0);
        for change in changes.iter().filter(|change| axle.has(change)) {
            // the new value of something, if there is one
            let new = |old: f32, by: f32| Some(if change.adds { old + by } else { by }).filter(|new| *new != 0.0);
            wheel.rim = new(wheel.rim, change.rim).unwrap_or(wheel.rim);
            wheel.tyre = new(wheel.tyre, change.tyre).unwrap_or(wheel.tyre);
            if let Some(width) = new(wheel.width, change.width) {
                // the rim gets wider with the tyre
                wheel.rim_width = if wheel.width > 0.0 { width * wheel.rim_width / wheel.width } else { 0.0 };
                wheel.width = width;
            }
            match change.adds {
                true => more_share += change.share,
                false if change.share > 0.0 => share = change.share,
                false => {}
            }
        }
        if share > 0.0 {
            wheel.rim = share * wheel.tyre;
        }
        if more_share != 0.0 {
            wheel.rim = (more_share * wheel.tyre + wheel.rim).max(0.0);
        }
        let complete = wheel.rim > 0.0 && wheel.tyre > 0.0 && wheel.width > 0.0;
        // the limits that the game sets
        complete.then(|| Wheel { rim: wheel.rim.min(0.99 * wheel.tyre).clamp(0.04, 4.99), tyre: wheel.tyre.clamp(0.05, 5.0), ..wheel })
    }
}

/// The radius and half the width of the collision shape at a wheel's bone. A `.zft` file has a list of the groups that it
/// breaks into, each with a bone and a first piece; each piece has a shape.
fn collision(file: &Resource, bone: u32) -> Option<(f32, f32)> {
    let short = |at: usize| file.get::<u16>(at).ok().map(usize::from);
    let [groups, pieces] = [file.near(0x20)?, file.near(0x28)?];
    let shapes = file.near(file.near(file.near(0x10)? + 0x20)? + 0x70)?;
    let group = (0..short(0x34)?).map(|number| groups + 0x70 * number).find(|group| file.get(group + 8).is_ok_and(|hash: u32| hash == bone))?;
    let piece = pieces + 0x50 * short(group + 0x1A)?;
    let shape = file.near(shapes + 8 * short(piece + 0x4A)?)?;
    let [half_width, radius] = [0x20, 0x28].map(|at| file.get::<f32>(shape + at).unwrap_or(0.0));
    // anything else is no wheel
    let fits = |size: f32| size > 0.0 && size < 10.0;
    (fits(half_width) && fits(radius)).then_some((radius, half_width))
}

/// Turns a vector around an axis by an angle, `turn` being the axis and the angle.
fn around(vector: [f32; 3], turn: [f32; 4]) -> [f32; 3] {
    let [x, y, z, angle] = turn;
    let Some(axis) = unit([x, y, z]).filter(|_| angle != 0.0) else { return vector };
    let (sine, cosine) = angle.sin_cos();
    let along: f32 = axis.iter().zip(vector).map(|(a, b)| a * b).sum();
    std::array::from_fn(|this| {
        let (next, last) = ((this + 1) % 3, (this + 2) % 3);
        let across = axis[next] * vector[last] - axis[last] * vector[next];
        vector[this] * cosine + across * sine + axis[this] * along * (1.0 - cosine)
    })
}

/// How a rim's or a tyre's model is put on a wheel.
struct Fitting<'a> {
    /// How much wider than its model, and how much larger.
    wide: f32,
    large: f32,
    /// How much larger its inner edge is.
    edge: f32,
    turn: [f32; 4],
    bone: &'a Bone,
}

impl Fitting<'_> {
    /// Turns a direction from the wheel's space into the vehicle's.
    fn turned(&self, vector: [f32; 3]) -> [f32; 3] {
        let vector = around(vector, self.turn);
        // the matrix leads to the bone; turned over, it leads back
        let matrix = &self.bone.inverse_bind;
        std::array::from_fn(|axis| (0..3).map(|row| matrix[4 * axis + row] * vector[row]).sum())
    }

    /// Which part of a vertex follows the inner edge.
    fn on_edge(geometry: &Geometry, vertex: usize, edge: &[bool]) -> f32 {
        let (Some(joints), Some(weights)) = (geometry.joints.get(vertex), geometry.weights.get(vertex)) else { return 0.0 };
        let all: f32 = weights.iter().map(|weight| f32::from(*weight)).sum();
        let on = |joint: u16| edge.get(joint as usize) == Some(&true);
        if all == 0.0 {
            return if on(joints[0]) { 1.0 } else { 0.0 };
        }
        joints.iter().zip(weights).filter(|(joint, _)| on(**joint)).map(|(_, weight)| f32::from(*weight)).sum::<f32>() / all
    }

    fn geometry(&self, old: &Geometry, edge: &[bool]) -> Geometry {
        let moved: [f32; 3] = {
            let matrix = &self.bone.inverse_bind;
            std::array::from_fn(|axis| -(0..3).map(|row| matrix[4 * axis + row] * matrix[12 + row]).sum::<f32>())
        };
        let mut new = Geometry { uvs: old.uvs.clone(), indices: old.indices.clone(), shader: old.shader, tints: old.tints.clone(), ..Default::default() };
        for (vertex, [x, y, z]) in old.positions.iter().enumerate() {
            let part = if self.edge == self.large { 0.0 } else { Self::on_edge(old, vertex, edge) };
            let large = self.large + part * (self.edge - self.large);
            let place = self.turned([x * self.wide, y * large, z * large]);
            new.positions.push(std::array::from_fn(|axis| place[axis] + moved[axis]));
            if let Some([x, y, z]) = old.normals.get(vertex) {
                // what is stretched one way gets flatter that way
                let normal = self.turned([x / self.wide, y / large, z / large]);
                new.normals.push(unit(normal).unwrap_or(normal));
            }
        }
        if self.wide < 0.0 {
            // seen in a mirror, the faces would look inwards
            new.indices.chunks_exact_mut(3).for_each(|face| face.swap(1, 2));
        }
        new
    }

    fn put(&self, model: &[Drawable]) -> Vec<Drawable> {
        let put = |old: &Drawable| {
            let edge: Vec<bool> = old.bones.iter().map(|bone| EDGE.contains(&bone.hash)).collect();
            Drawable {
                geometries: old.geometries.iter().map(|geometry| self.geometry(geometry, &edge)).collect(),
                diffuse: old.diffuse.clone(),
                bump: old.bump.clone(),
                finish: old.finish.clone(),
                name: old.name.clone(),
                ..Default::default()
            }
        };
        model.iter().map(put).collect()
    }
}

/// Half of how high a model is.
fn radius(model: &[Drawable]) -> Option<f32> {
    let boxes = model.iter().flat_map(|drawable| &drawable.geometries).map(|geometry| bounds(&geometry.positions));
    let (low, high) = boxes.fold((f32::MAX, f32::MIN), |(low, high), [from, to]| (low.min(from[2]), high.max(to[2])));
    Some((high - low) / 2.0).filter(|radius| *radius > 0.0)
}

/// The wheels of the vehicle in `file`, each a rim and a tyre, given as the parts and their models.
///
/// The attachments of the rims on the right side only turn them around the axle, which would leave their outer side inside.
/// So the game must mirror them; the few rims that are really turned around have "mirror" set, which then seems to say that
/// it has been done. Tyres are always turned around on the right side.
pub fn all(file: &Resource, bones: &[Bone], recipe: &Recipe, [(rim, rim_model), (tyre, tyre_model)]: [(&Part, &Vec<Drawable>); 2]) -> Vec<Drawable> {
    let (Some(rim_radius), Some(tyre_radius)) = (radius(rim_model), radius(tyre_model)) else { return Vec::new() };
    let mut wheels = Vec::new();
    for on_rim in &rim.attachments {
        let fitted = || {
            let axle = Axle::of(on_rim.bone)?;
            let bone = bones.iter().find(|bone| bone.hash == on_rim.bone)?;
            let on_tyre = tyre.attachments.iter().find(|attachment| attachment.bone == on_rim.bone)?;
            let (radius, half_width) = collision(file, on_rim.bone)?;
            let [front, back, middle] = recipe.rims;
            let own = match axle {
                Axle::Front => front,
                Axle::Middle if middle > 0.0 => middle,
                _ => back,
            };
            Some((bone, on_tyre, Wheel::new(own, radius, half_width, &recipe.changes, axle)?))
        };
        let Some((bone, on_tyre, wheel)) = fitted() else { continue };
        let mirrored = !on_rim.left && !on_rim.mirror;
        // the models are half as wide as what they stand for
        let wide = 2.0 * wheel.rim_width * if mirrored { -1.0 } else { 1.0 };
        let large = wheel.rim / rim_radius;
        wheels.extend(Fitting { wide, large, edge: large, turn: on_rim.turn, bone }.put(rim_model));
        wheels.extend(Fitting { wide: 2.0 * wheel.width, large: wheel.tyre / tyre_radius, edge: large, turn: on_tyre.turn, bone }.put(tyre_model));
    }
    wheels
}

#[cfg(test)]
mod tests;
