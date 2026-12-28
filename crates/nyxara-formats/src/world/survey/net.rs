//! Roads and pavements: points, and links between them that may lead into the file of another square of the map.

use nyxara_core::hash::joaat_exact;
use nyxara_formats::pso::{Layout, Record};
use nyxara_formats::world::survey::sketch::Sketch;
use std::collections::{HashMap, HashSet};

/// The sorts of roads by their numbers.
pub const ROADS: [&str; 13] = [
    "RC_Highway", "RC_Expressway", "RC_A", "RC_B", "RC_C", "RC_Offroad", "RC_Alleyway", "RC_Private", "RC_Restricted", "RC_Service", "RC_CarPark", "RC_TrainTrack", "RC_BikeLane",
];

/// The number of a point's square, and its own in there.
type Address = [u16; 2];

struct Link {
    ends: [Address; 2],
    /// How far it goes to the left and to the right of the line between its points.
    sides: [f32; 2],
}

#[derive(Default)]
pub struct Net {
    /// Where each point is, and what sort of way goes there.
    points: HashMap<Address, ([f32; 3], u8)>,
    links: Vec<Link>,
    walks: bool,
}

fn at<T: nyxara_core::resource::Value>(record: &Record, place: usize) -> Option<T> {
    nyxara_core::resource::value(record.bytes, place)
}

impl Net {
    pub fn roads(layout: &Layout, points: u32, links: u32) -> Net {
        let id = |record: &Record, member: &str| record.get::<f32>(joaat_exact(member)).filter(|number| number.is_finite()).unwrap_or(0.0);
        let link = |link: Record| {
            let ([there, back], lane) = (at::<[u8; 2]>(&link, 0x1A)?, id(&link, "LaneWidth").clamp(2.0, 8.0));
            // one drives on the right
            let half = id(&link, "CentralReservationWidth").clamp(0.0, 60.0) / 2.0;
            let sides = if there == 0 || back == 0 { [there.max(back).max(1) as f32 * lane / 2.0; 2] } else { [back, there].map(|lanes| lanes as f32 * lane + half) };
            Some(Link { ends: [at(&link, 0)?, at(&link, 4)?], sides })
        };
        Net {
            points: layout.all(points).filter_map(|point| Some((at(&point, 0x14)?, (at(&point, 0)?, at(&point, 0x2B)?)))).collect(),
            links: layout.all(links).filter_map(link).collect(),
            walks: false,
        }
    }

    pub fn pavements(layout: &Layout, points: u32, links: u32) -> Net {
        Net {
            points: layout.all(points).filter_map(|point| Some((at(&point, 0)?, (point.get(joaat_exact("Position"))?, 0)))).collect(),
            links: layout.all(links).filter_map(|link| Some(Link { ends: [at(&link, 0)?, at(&link, 4)?], sides: [0.75; 2] })).collect(),
            walks: true,
        }
    }

    pub fn join(&mut self, other: Net) {
        self.points.extend(other.points);
        self.links.extend(other.links);
        self.walks |= other.walks;
    }

    /// Every link as a band, once: many are kept in both directions.
    pub fn draw(&self, sketch: &mut Sketch) {
        let mut done = HashSet::new();
        for link in &self.links {
            let [from, to] = link.ends;
            let (Some(a), Some(b)) = (self.points.get(&from), self.points.get(&to)) else { continue };
            if from == to || !done.insert([from.min(to), from.max(to)]) { continue; }
            // where two sorts meet, the link belongs to the smaller road
            let part = if self.walks { "pavement" } else { ROADS.get(a.1.max(b.1) as usize).map_or("other", |name| &name[3..]) };
            sketch.band(part, &[a.0, b.0], |_| link.sides);
        }
    }
}
