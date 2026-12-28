//! The triangles of a geometry. They come in small groups, the meshlets, so that the game can skip those that face away or
//! are out of sight. A meshlet has a list of up to 128 vertices, and its triangles count in this list.
//!
//! The buffer has the numbers of meshlets, triangles and vertices, then a record of 16 bytes for each meshlet, all
//! triangles, and all lists of vertices.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::Resource;
use std::ops::Range;

pub struct Meshlet {
    /// Where its record is.
    pub at: usize,
    vertices: Range<usize>,
    triangles: Range<usize>,
}

pub struct Meshlets {
    pub all: Vec<Meshlet>,
    /// The lists of vertices, one after another.
    vertices: Vec<u32>,
    /// Three places in the meshlet's list, 7 bits each.
    triangles: Vec<u32>,
}

/// How many bytes the contents of a buffer have.
pub fn length(file: &Resource, buffer: usize) -> Result<usize> {
    // the upper four bits of the width stand for something else
    Ok(file.get::<u32>(buffer + 8)? as usize * (file.get::<u16>(buffer + 0xC)? & 0xFFF) as usize)
}

/// A record has only the lower half of where its part of a list starts. As the parts follow each other, the rest is known.
fn full(start: u16, before: usize) -> usize {
    before + start.wrapping_sub(before as u16) as usize
}

impl Meshlets {
    pub fn read(file: &Resource, buffer: usize) -> Result<Meshlets> {
        let at = file.far(buffer + 0x18).context("the triangles are missing")?;
        let count = file.get::<u16>(at)? as usize;
        let [triangles, vertices] = file.get::<[u32; 2]>(at + 4)?.map(|count| count as usize);
        let records = at + 12;
        let first_triangle = records + 16 * count;
        let first_vertex = first_triangle + 4 * triangles;

        let mut starts = Vec::with_capacity(count + 1);
        let mut before = [0; 2];
        for record in 0..count {
            let start: [u16; 2] = file.get(records + 16 * record + 4)?;
            before = [full(start[0], before[0]), full(start[1], before[1])];
            starts.push(before);
        }
        starts.push([vertices, triangles]);
        let meshlet = |(number, ends): (usize, &[[usize; 2]])| {
            let ([vertex, triangle], [last_vertex, last_triangle]) = (ends[0], ends[1]);
            ensure!(vertex <= last_vertex && triangle <= last_triangle, "meshlet {number} starts behind the end of the lists");
            Ok(Meshlet { at: records + 16 * number, vertices: vertex..last_vertex, triangles: triangle..last_triangle })
        };
        Ok(Meshlets {
            all: starts.windows(2).enumerate().map(meshlet).collect::<Result<_>>()?,
            vertices: file.list::<u16>(first_vertex, vertices)?.into_iter().map(u32::from).collect(),
            triangles: file.list(first_triangle, triangles)?,
        })
    }

    /// The vertices of one meshlet.
    pub fn vertices(&self, meshlet: &Meshlet) -> &[u32] {
        &self.vertices[meshlet.vertices.clone()]
    }

    /// The three vertices of each triangle.
    pub fn corners(&self) -> Result<Vec<u32>> {
        let mut corners = Vec::with_capacity(3 * self.triangles.len());
        for meshlet in &self.all {
            let vertices = self.vertices(meshlet);
            for triangle in &self.triangles[meshlet.triangles.clone()] {
                for corner in [0, 7, 14] {
                    let place = (triangle >> corner & 0x7F) as usize;
                    corners.push(*vertices.get(place).with_context(|| format!("a triangle has vertex {place} of a meshlet with {}", vertices.len()))?);
                }
            }
        }
        Ok(corners)
    }
}
