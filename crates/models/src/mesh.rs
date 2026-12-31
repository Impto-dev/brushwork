//! A model as it comes out of a file: objects made of triangles, in metres, with Z up.

use scene::math::*;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Tri {
    /// Counter-clockwise seen from outside.
    pub at: [Vec3; 3],
    pub normal: [Vec3; 3],
    /// From the top left of the picture, 1 is the whole picture.
    pub uv: [[f64; 2]; 3],
    pub paint: usize,
}

impl Tri {
    pub fn cross(&self) -> Vec3 {
        let [a, b, c] = self.at;
        cross(sub(b, a), sub(c, a))
    }

    pub fn map(&self, f: impl Fn(Vec3) -> Vec3) -> Tri {
        Tri {
            at: self.at.map(f),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Object {
    pub name: String,
    pub tris: Vec<Tri>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum See {
    Solid,
    /// Holes where the picture is clear, such as leaves.
    Holes,
    Through,
}

/// What a surface looks like.
#[derive(Debug, Clone)]
pub struct Paint {
    pub name: String,
    /// Goes over the picture. 1 is full, in the brightness people see.
    pub color: [f64; 4],
    /// A file in memory, such as a PNG.
    pub picture: Option<Vec<u8>>,
    pub see: See,
    pub two_sided: bool,
}

impl Paint {
    pub fn plain(name: &str) -> Paint {
        Paint {
            name: name.into(),
            color: [0.8, 0.8, 0.8, 1.0],
            picture: None,
            see: See::Solid,
            two_sided: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Shape {
    pub objects: Vec<Object>,
    pub paints: Vec<Paint>,
    /// Things that did not come along, in words for the person.
    pub notes: Vec<String>,
}

impl Shape {
    pub fn count(&self) -> usize {
        self.objects.iter().map(|o| o.tris.len()).sum()
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let all = self.objects.iter().flat_map(|o| &o.tris);
        bounds(all.flat_map(|t| t.at))
    }
}

pub fn bounds(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |now, p| {
        let (low, high) = now.unwrap_or((p, p));
        Some((
            [0, 1, 2].map(|i| p[i].min(low[i])),
            [0, 1, 2].map(|i| p[i].max(high[i])),
        ))
    })
}
