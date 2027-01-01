//! Turns a map into flat lists of points that a graphics card can draw.
//! It only reads the map. Nothing here changes the file.

pub mod brush;
pub mod math;
pub mod terrain;

use math::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use terrain::Terrain;
use vmf::{Block, Document};

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Brush,
    Entity,
}

/// Something in the map that can be listed and selected.
#[derive(Debug, Serialize)]
pub struct Item {
    /// Stays the same while the map is open, through edits and undo.
    pub key: u32,
    pub kind: Kind,
    /// The map's own number for it.
    pub id: String,
    /// Class for entities, main material for brushes.
    pub label: String,
    pub name: String,
    /// The entity this brush belongs to.
    pub parent: Option<usize>,
    /// Hidden in the editor that saved the map.
    pub hidden: bool,
    /// Hidden, and left out of the game too.
    pub skipped: bool,
    /// Numbers of the groups it is in.
    pub groups: Vec<u32>,
    /// A brush whose sides do not close into a solid shape.
    pub broken: bool,
    pub origin: Option<Vec3>,
    pub angles: Vec3,
    pub model: String,
    pub skin: usize,
    pub scale: f64,
    pub low: Vec3,
    pub high: Vec3,
    pub sides: usize,
    /// Sides of a brush that are terrain.
    pub land: Vec<usize>,
    pub materials: Vec<usize>,
    pub values: Vec<(String, String)>,
    pub outputs: Vec<(String, String)>,
    /// First line and number of lines in `edges`.
    pub edges: [usize; 2],
}

/// A run of triangles that share a material.
#[derive(Debug, Serialize)]
pub struct Batch {
    pub material: usize,
    pub start: usize,
    pub count: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Scene {
    pub items: Vec<Item>,
    pub materials: Vec<String>,
    pub batches: Vec<Batch>,
    /// Position, normal, texture position in pixels, blend: 9 numbers for each point.
    #[serde(skip)]
    pub vertices: Vec<f32>,
    #[serde(skip)]
    pub indices: Vec<u32>,
    /// Item, first index, index count and side number of every side, in index order.
    #[serde(skip)]
    pub faces: Vec<u32>,
    /// Two positions for each line.
    #[serde(skip)]
    pub edges: Vec<f32>,
}

impl Scene {
    /// The files of every material and model in it, without the files those need.
    pub fn files(&self) -> Vec<String> {
        let materials = self.materials.iter().map(|m| format!("materials/{m}.vmt"));
        let models = self.items.iter().map(|i| i.model.clone());
        materials.chain(models.filter(|m| !m.is_empty())).collect()
    }
}

struct Face {
    item: usize,
    side: usize,
    material: usize,
    indices: Vec<u32>,
}

#[derive(Default)]
struct Builder<'a> {
    /// Build only these, for a preview.
    only: Option<&'a HashSet<u32>>,
    /// Hidden things stay out of the game.
    leaves_out: bool,
    out: Scene,
    faces: Vec<Face>,
    materials: HashMap<String, usize>,
}

/// Half the size of the box drawn for an entity with no brushes.
const MARK: f64 = 8.0;

pub fn build(map: &Document) -> Scene {
    build_with(map, None)
}

/// Just these brushes and entities. An entity brings its brushes along.
pub fn build_only(map: &Document, keys: &HashSet<u32>) -> Scene {
    build_with(map, Some(keys))
}

fn build_with(map: &Document, only: Option<&HashSet<u32>>) -> Scene {
    let mut b = Builder {
        only,
        leaves_out: map.leaves_hidden_out(),
        ..Default::default()
    };
    for world in map.blocks("world") {
        b.solids(world, None, false);
    }
    for e in map.blocks("entity") {
        b.entity(e, false);
    }
    for e in map.blocks("hidden").flat_map(|h| h.blocks("entity")) {
        b.entity(e, true);
    }
    b.finish()
}

/// The groups a brush or entity says it is in.
pub fn groups_of(b: &Block) -> Vec<u32> {
    let all = b.blocks("editor").flat_map(|e| e.pairs());
    all.filter(|(k, _)| k.eq_ignore_ascii_case("visgroupid"))
        .filter_map(|(_, v)| v.trim().parse().ok())
        .collect()
}

impl Builder<'_> {
    fn wanted(&self, block: &Block) -> bool {
        self.only.is_none_or(|o| o.contains(&block.key()))
    }

    fn solids(&mut self, owner: &Block, parent: Option<usize>, hidden: bool) {
        let all = parent.is_some();
        for s in owner.blocks("solid") {
            if !all && !self.wanted(s) {
                continue;
            }
            self.brush(s, parent, hidden);
        }
        for s in owner.blocks("hidden").flat_map(|h| h.blocks("solid")) {
            if !all && !self.wanted(s) {
                continue;
            }
            self.brush(s, parent, true);
        }
    }

    fn material(&mut self, name: &str) -> usize {
        if let Some(i) = self.materials.get(name) {
            return *i;
        }
        let i = self.out.materials.len();
        self.out.materials.push(name.to_string());
        self.materials.insert(name.to_string(), i);
        i
    }

    fn line(&mut self, a: Vec3, b: Vec3) {
        self.out.edges.extend(a.iter().chain(&b).map(|n| *n as f32));
    }

    fn vertex(&mut self, p: Vec3, n: Vec3, uv: [f64; 2], blend: f64) -> u32 {
        let i = self.out.vertices.len() / 9;
        let all = p.iter().chain(&n).chain(&uv).chain([&blend]);
        self.out.vertices.extend(all.map(|n| *n as f32));
        i as u32
    }

    fn brush(&mut self, solid: &Block, parent: Option<usize>, hidden: bool) {
        let index = self.out.items.len();
        let sides = brush::sides(solid);
        let first_edge = self.out.edges.len() / 6;
        let mut seen = HashSet::new();
        let mut materials: Vec<usize> = Vec::new();
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        // When one side is terrain the game leaves out the other sides.
        let bent = sides
            .iter()
            .any(|(b, _)| b.blocks("dispinfo").next().is_some());
        for (number, (block, side)) in sides.iter().enumerate() {
            let material = self.material(&side.material);
            if !materials.contains(&material) {
                materials.push(material);
            }
            for (i, p) in side.corners.iter().enumerate() {
                (0..3).for_each(|n| {
                    low[n] = low[n].min(p[n]);
                    high[n] = high[n].max(p[n]);
                });
                // Two sides share every edge. Draw it once.
                let q = side.corners[(i + 1) % side.corners.len()];
                let key = |p: Vec3| p.map(|n| (n * 16.0).round() as i64);
                let (a, b) = (key(*p).min(key(q)), key(*p).max(key(q)));
                if seen.insert((a, b)) {
                    self.line(*p, q);
                }
            }
            let mut indices = Vec::new();
            if bent {
                let info = block.blocks("dispinfo").next();
                if let Some(t) = info.and_then(|i| Terrain::read(i, side)) {
                    let first = (self.out.vertices.len() / 9) as u32;
                    for p in &t.points {
                        self.vertex(p.position, p.normal, side.uv(p.flat), p.blend);
                    }
                    indices.extend(t.triangles().iter().flatten().map(|i| first + *i as u32));
                }
            } else {
                let ids: Vec<u32> = side
                    .corners
                    .iter()
                    .map(|p| self.vertex(*p, side.normal, side.uv(*p), 0.0))
                    .collect();
                for i in 2..ids.len() {
                    indices.extend([ids[0], ids[i - 1], ids[i]]);
                }
            }
            if !hidden && !indices.is_empty() {
                self.faces.push(Face {
                    item: index,
                    side: number,
                    material,
                    indices,
                });
            }
        }
        let land = sides.iter().enumerate();
        let land = land.filter(|(_, (b, _))| b.blocks("dispinfo").next().is_some());
        let land = land.map(|(i, _)| i).collect();
        let broken = sides.len() < 4 || sides.iter().any(|(_, s)| s.corners.is_empty());
        if low[0] > high[0] {
            (low, high) = ([0.0; 3], [0.0; 3]);
        }
        let label = materials.first().map(|m| self.out.materials[*m].clone());
        self.out.items.push(Item {
            key: solid.key(),
            kind: Kind::Brush,
            id: solid.get("id").unwrap_or_default(),
            label: label.unwrap_or_default(),
            name: String::new(),
            parent,
            hidden,
            // Brushes of a hidden entity go where the entity goes.
            skipped: hidden
                && match parent.map(|p| &self.out.items[p]) {
                    Some(p) if p.hidden => p.skipped,
                    _ => self.leaves_out || !solid.is_unseen(),
                },
            groups: groups_of(solid),
            broken,
            origin: None,
            angles: [0.0; 3],
            model: String::new(),
            skin: 0,
            scale: 1.0,
            low,
            high,
            sides: sides.len(),
            land,
            materials,
            values: Vec::new(),
            outputs: Vec::new(),
            edges: [first_edge, self.out.edges.len() / 6 - first_edge],
        });
    }

    fn entity(&mut self, e: &Block, hidden: bool) {
        if !self.wanted(e) {
            return self.solids(e, None, hidden);
        }
        let index = self.out.items.len();
        let get = |key: &str| e.get(key).unwrap_or_default();
        let number = |key: &str| get(key).trim().parse::<f64>().ok();
        let point = e.blocks("solid").next().is_none() && e.blocks("hidden").next().is_none();
        let origin = vec3(&get("origin")).or(point.then_some([0.0; 3]));
        let at = origin.unwrap_or_default();
        let mark = if point { MARK } else { 0.0 };
        let (low, high) = (at.map(|n| n - mark), at.map(|n| n + mark));
        let first_edge = self.out.edges.len() / 6;
        if point {
            let corner =
                |i: usize| [0, 1, 2].map(|n| if i >> n & 1 == 1 { high[n] } else { low[n] });
            for i in 0..8 {
                for n in (0..3).filter(|n| i >> n & 1 == 0) {
                    self.line(corner(i), corner(i | 1 << n));
                }
            }
        }
        let model = get("model").to_lowercase().replace('\\', "/");
        let scale = number("modelscale").or(number("uniformscale"));
        self.out.items.push(Item {
            key: e.key(),
            kind: Kind::Entity,
            id: get("id"),
            label: get("classname"),
            name: get("targetname"),
            parent: None,
            hidden,
            skipped: hidden && (self.leaves_out || !e.is_unseen()),
            groups: groups_of(e),
            broken: false,
            origin,
            angles: vec3(&get("angles")).unwrap_or_default(),
            model: if model.ends_with(".mdl") {
                model
            } else {
                String::new()
            },
            skin: number("skin").unwrap_or(0.0).max(0.0) as usize,
            scale: scale.filter(|s| *s > 0.0).unwrap_or(1.0),
            low,
            high,
            sides: 0,
            land: Vec::new(),
            materials: Vec::new(),
            values: e.pairs().collect(),
            outputs: e.blocks("connections").flat_map(|c| c.pairs()).collect(),
            edges: [first_edge, self.out.edges.len() / 6 - first_edge],
        });
        self.solids(e, Some(index), hidden);
        if !point {
            let children = &self.out.items[index + 1..];
            let low = [0, 1, 2].map(|n| children.iter().map(|c| c.low[n]).fold(f64::MAX, f64::min));
            let high =
                [0, 1, 2].map(|n| children.iter().map(|c| c.high[n]).fold(f64::MIN, f64::max));
            if !children.is_empty() {
                self.out.items[index].low = low;
                self.out.items[index].high = high;
            }
        }
    }

    fn finish(mut self) -> Scene {
        self.faces.sort_by_key(|f| f.material);
        let out = &mut self.out;
        for f in self.faces {
            let start = out.indices.len();
            out.faces.extend([
                f.item as u32,
                start as u32,
                f.indices.len() as u32,
                f.side as u32,
            ]);
            out.indices.extend(&f.indices);
            match out.batches.last_mut() {
                Some(b) if b.material == f.material => b.count += f.indices.len(),
                _ => out.batches.push(Batch {
                    material: f.material,
                    start,
                    count: f.indices.len(),
                }),
            }
        }
        self.out
    }
}
