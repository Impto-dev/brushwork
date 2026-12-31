//! Draws a map without a window or a graphics card, for tools that have neither.

pub mod bake;
mod draw;
mod light;
mod shot;
mod skin;
mod text;

use content::{model::Model, Content};
use draw::{Camera, Canvas, Point, Triangle, NOTHING};
use scene::{math::*, Item, Kind, Scene};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

pub use shot::{Lens, Plan, Shot};
pub use skin::Store;

/// Red, green and blue for every pixel, from the top left.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
    /// Textures and models the game does not have.
    pub missing: BTreeSet<String>,
    /// Units between the lines, when the picture has them.
    pub grid: Option<f64>,
}

impl Picture {
    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        // Writing to memory can't fail, and the sizes always match.
        let write = |e: png::Encoder<&mut Vec<u8>>| -> Result<(), png::EncodingError> {
            let mut w = e.write_header()?;
            w.write_image_data(&self.data)?;
            w.finish()
        };
        write(e).expect("a picture in memory");
        out
    }
}

/// Finer than the picture, so edges are smooth.
const FINE: usize = 2;
const SKY: [f32; 3] = [0.55, 0.68, 0.8];
const EMPTY: [f32; 3] = [0.24, 0.24, 0.26];

/// How the game treats a texture made for the editor.
#[derive(PartialEq, Clone, Copy)]
enum Tool {
    /// A normal texture.
    None,
    Sky,
    Unseen,
    /// Unseen, but light does not go through it.
    Dark,
}

fn tool(material: &str) -> Tool {
    let Some(name) = material.strip_prefix("tools/tools") else {
        return Tool::None;
    };
    const UNSEEN: [&str; 13] = [
        "trigger",
        "clip",
        "playerclip",
        "npcclip",
        "hint",
        "skip",
        "invisible",
        "areaportal",
        "occluder",
        "blockbullets",
        "block_los",
        "origin",
        "fog",
    ];
    match name {
        n if n.starts_with("skybox") => Tool::Sky,
        n if n.starts_with("blocklight") => Tool::Dark,
        n if UNSEEN.iter().any(|u| n.starts_with(u)) => Tool::Unseen,
        _ => Tool::None,
    }
}

#[derive(Default)]
struct Things {
    triangles: Vec<Triangle>,
    skins: Vec<Arc<skin::Skin>>,
    known: HashMap<String, usize>,
    missing: BTreeSet<String>,
}

impl Things {
    fn skin(&mut self, content: &Content, store: &mut Store, name: &str) -> usize {
        if let Some(i) = self.known.get(name) {
            return *i;
        }
        let skin = store.skin(content, name);
        if skin.missing {
            self.missing.insert(name.into());
        }
        self.skins.push(skin);
        self.known.insert(name.into(), self.skins.len() - 1);
        self.skins.len() - 1
    }

    /// One plain colour.
    fn paint(&mut self, color: [f32; 3]) -> usize {
        self.skins.push(Arc::new(skin::Skin::plain(color)));
        self.skins.len() - 1
    }

    fn brushes(&mut self, scene: &Scene, content: &Content, store: &mut Store, labels: bool) {
        for b in &scene.batches {
            let name = &scene.materials[b.material];
            let kind = tool(name);
            let unseen = matches!(kind, Tool::Unseen | Tool::Dark);
            if kind == Tool::Sky || (unseen && !labels) {
                continue;
            }
            let skin = self.skin(content, store, name);
            let size = self.skins[skin].size;
            let faces = scene.faces.as_chunks::<4>().0.iter();
            let mine = faces.filter(|f| (b.start..b.start + b.count).contains(&(f[1] as usize)));
            for f in mine {
                let range = f[1] as usize..(f[1] + f[2]) as usize;
                for t in scene.indices[range].as_chunks::<3>().0 {
                    let points = t.map(|i| {
                        let v = &scene.vertices[i as usize * 9..][..9];
                        Point {
                            at: [v[0], v[1], v[2]].map(f64::from),
                            normal: [v[3], v[4], v[5]],
                            uv: [v[6] / size[0], v[7] / size[1]],
                            blend: v[8],
                        }
                    });
                    self.triangles.push(Triangle {
                        points,
                        skin,
                        item: f[0],
                        ghost: unseen,
                    });
                }
            }
        }
    }

    fn model(
        &mut self,
        content: &Content,
        store: &mut Store,
        model: &Model,
        item: u32,
        place: &dyn Fn(Vec3) -> Vec3,
        turn: &dyn Fn(Vec3) -> Vec3,
    ) {
        for mesh in &model.meshes {
            let skin = self.skin(content, store, &mesh.material);
            let range = mesh.start..mesh.start + mesh.count;
            for t in model.indices[range].as_chunks::<3>().0 {
                let points = t.map(|i| {
                    let v = &model.vertices[i as usize * 8..][..8];
                    let normal = turn([v[3], v[4], v[5]].map(f64::from));
                    Point {
                        at: place([v[0], v[1], v[2]].map(f64::from)),
                        normal: normal.map(|n| n as f32),
                        uv: [v[6], v[7]],
                        blend: 0.0,
                    }
                });
                self.triangles.push(Triangle {
                    points,
                    skin,
                    item,
                    ghost: false,
                });
            }
        }
    }

    fn cube(&mut self, low: Vec3, high: Vec3, skin: usize, item: u32) {
        for axis in 0..3 {
            for side in [0, 1] {
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                let corner = |i: usize, j: usize| {
                    let mut p = [0.0; 3];
                    p[axis] = if side == 1 { high[axis] } else { low[axis] };
                    p[a] = if i == 1 { high[a] } else { low[a] };
                    p[b] = if j == 1 { high[b] } else { low[b] };
                    p
                };
                let mut normal = [0.0; 3];
                normal[axis] = if side == 1 { 1.0 } else { -1.0 };
                let mut round = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                if side == 0 {
                    round.reverse();
                }
                for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                    let points = [round[a], round[b], round[c]].map(|at| Point {
                        at,
                        normal,
                        uv: [0.0; 2],
                        blend: 0.0,
                    });
                    self.triangles.push(Triangle {
                        points,
                        skin,
                        item,
                        ghost: false,
                    });
                }
            }
        }
    }
}

/// Turns a direction by the angles of an entity: up and down, around, and sideways.
pub fn turned(p: Vec3, angles: Vec3) -> Vec3 {
    let [pitch, yaw, roll] = angles.map(|a| a.to_radians().sin_cos());
    let p = [
        p[0],
        p[1] * roll.1 - p[2] * roll.0,
        p[1] * roll.0 + p[2] * roll.1,
    ];
    let p = [
        p[0] * pitch.1 + p[2] * pitch.0,
        p[1],
        p[2] * pitch.1 - p[0] * pitch.0,
    ];
    [
        p[0] * yaw.1 - p[1] * yaw.0,
        p[0] * yaw.0 + p[1] * yaw.1,
        p[2],
    ]
}

/// A box in place of something that has no shape of its own.
fn mark(i: &Item) -> (Vec3, Vec3, [f32; 3]) {
    let at = i.origin.unwrap_or_default();
    let class = i.label.to_lowercase();
    match class.as_str() {
        c if c.starts_with("info_player") || c == "gmod_player_start" => (
            add(at, [-16.0, -16.0, 0.0]),
            add(at, [16.0, 16.0, 72.0]),
            [0.25, 0.8, 0.35],
        ),
        c if c.starts_with("light") => (add(at, [-6.0; 3]), add(at, [6.0; 3]), [1.0, 0.9, 0.35]),
        _ => (i.low, i.high, [0.75, 0.45, 0.95]),
    }
}

/// Takes a picture. `pick` is shown in orange.
pub fn take(
    scene: &Scene,
    content: &Content,
    store: &mut Store,
    shot: &Shot,
    pick: &HashSet<u32>,
) -> Picture {
    let mut all = Things::default();
    all.brushes(scene, content, store, shot.labels);
    for (n, i) in scene.items.iter().enumerate() {
        let point = i.kind == Kind::Entity && i.sides == 0 && i.origin.is_some();
        // An entity that has brushes is as large as they are.
        let point = point && (i.high[0] - i.low[0] <= 16.0 || !i.model.is_empty());
        if !point || i.hidden {
            continue;
        }
        if !i.model.is_empty() {
            if let Some(m) = store.model(content, &i.model, i.skin) {
                let at = i.origin.unwrap_or_default();
                let place = |p: Vec3| add(at, mul(turned(p, i.angles), i.scale));
                let turn = |n: Vec3| turned(n, i.angles);
                all.model(content, store, &m, n as u32, &place, &turn);
                continue;
            }
            if !content.is_empty() {
                all.missing.insert(i.model.clone());
            }
        }
        // The game shows no boxes, and neither does a picture of the light.
        if shot.labels || !shot.lit {
            let (low, high, color) = mark(i);
            let skin = all.paint(if i.model.is_empty() {
                color
            } else {
                [1.0, 0.0, 1.0]
            });
            all.cube(low, high, skin, n as u32);
        }
    }
    let open = scene.materials.iter().any(|m| tool(m) == Tool::Sky);
    let ground = if open { SKY } else { EMPTY };
    let picked: Vec<bool> = scene
        .items
        .iter()
        .map(|i| {
            let owner = i.parent.map(|p| scene.items[p].key);
            pick.contains(&i.key) || owner.is_some_and(|o| pick.contains(&o))
        })
        .collect();
    let props = if shot.lit {
        bake::props(scene, content, store)
    } else {
        Vec::new()
    };
    let light = |canvas: &mut Canvas, camera: &Camera| {
        let lamps = light::Lamps::read(scene, true, false);
        light::shine(
            canvas,
            camera,
            &lamps,
            &bake::blockers(scene, content, &props),
        );
    };
    let mut p = render(&all, shot, ground, &picked, &light);
    if shot.labels {
        text::numbers(scene, &mut p.1, &mut p.0);
    }
    p.0
}

/// Whether the game's compiler gives something a shadow: walls, detail and props that never move.
fn casts(scene: &Scene, item: usize) -> bool {
    let mut i = &scene.items[item];
    if let Some(parent) = i.parent {
        i = &scene.items[parent];
    } else if i.kind == Kind::Brush {
        return true;
    }
    let on = |key: &str| {
        let mut all = i.values.iter();
        all.any(|(k, v)| k.eq_ignore_ascii_case(key) && v.trim() == "1")
    };
    match i.label.to_lowercase().as_str() {
        "func_detail" => true,
        "prop_static" => !on("disableshadows"),
        _ => on("vrad_brush_cast_shadows"),
    }
}

/// `light` lights the picture, when it should be lit.
fn render(
    all: &Things,
    shot: &Shot,
    ground: [f32; 3],
    picked: &[bool],
    light: &dyn Fn(&mut Canvas, &Camera),
) -> (Picture, Canvas) {
    let (width, height) = (shot.width * FINE, shot.height * FINE);
    let camera = Camera::new(shot, width, height);
    let size = width * height;
    let mut canvas = Canvas {
        width,
        height,
        color: vec![ground; size],
        depth: vec![0.0; size],
        item: vec![NOTHING; size],
        normal: vec![[0.0; 3]; size],
    };
    let between = |canvas: &mut Canvas| {
        if shot.lit {
            light(canvas, &camera);
        } else {
            shade(canvas);
        }
    };
    draw::draw(
        &all.triangles,
        &all.skins,
        &camera,
        shot.cut,
        &mut canvas,
        &between,
    );
    if !picked.is_empty() {
        for (c, i) in canvas.color.iter_mut().zip(&canvas.item) {
            if picked.get(*i as usize) == Some(&true) {
                *c = std::array::from_fn(|n| c[n] * 0.45 + [1.0, 0.5, 0.05][n] * 0.55);
            }
        }
    }
    let mut data = Vec::with_capacity(shot.width * shot.height * 3);
    for y in 0..shot.height {
        for x in 0..shot.width {
            let spots = (0..FINE * FINE)
                .map(|i| canvas.color[(y * FINE + i / FINE) * width + x * FINE + i % FINE]);
            let sum = spots.fold([0.0; 3], |sum: [f32; 3], c| {
                std::array::from_fn(|n| sum[n] + c[n].clamp(0.0, 1.0))
            });
            data.extend(sum.map(|n| (n / (FINE * FINE) as f32 * 255.0) as u8));
        }
    }
    let mut picture = Picture {
        width: shot.width,
        height: shot.height,
        data,
        missing: all.missing.clone(),
        grid: None,
    };
    if let Lens::Plan(across) = shot.lens {
        text::grid(shot, across, &mut picture);
    }
    (picture, canvas)
}

/// Fixed light, and a dark line where one thing ends and another starts.
fn shade(canvas: &mut Canvas) {
    let width = canvas.width;
    for i in 0..canvas.color.len() {
        if canvas.item[i] == NOTHING {
            continue;
        }
        let n = canvas.normal[i];
        let light = if n == [0.0; 3] { 1.0 } else { draw::plain(n) };
        let differs = |j: usize| {
            j < canvas.item.len()
                && (canvas.item[j] != canvas.item[i]
                    || (0..3).map(|k| canvas.normal[j][k] * n[k]).sum::<f32>() < 0.5
                        && canvas.normal[j] != n)
        };
        let edge = differs(i + 1) || differs(i + width);
        let k = if edge { light * 0.55 } else { light };
        canvas.color[i] = canvas.color[i].map(|c| c * k);
    }
}

/// Small pictures of textures or models with a number under each, in rows of six.
pub fn sheet(names: &[String], models: bool, content: &Content, store: &mut Store) -> Picture {
    const TILE: usize = 148;
    const ROW: usize = 6;
    let rows = names.len().div_ceil(ROW).max(1);
    let mut out = Picture {
        width: TILE * ROW.min(names.len().max(1)),
        height: (TILE + 14) * rows,
        data: Vec::new(),
        missing: BTreeSet::new(),
        grid: None,
    };
    out.data = vec![40; out.width * out.height * 3];
    for (n, name) in names.iter().enumerate() {
        let (x, y) = (n % ROW * TILE, n / ROW * (TILE + 14));
        let small = TILE - 4;
        if models {
            if let Some(m) = store.model(content, name, 0) {
                let (low, high) = model_box(&m);
                let mut all = Things::default();
                all.model(content, store, &m, 0, &|p| p, &|n| n);
                let shot = Shot::corner(low, high, 35.0, small, small);
                let p = render(&all, &shot, [0.33, 0.35, 0.38], &[], &|_, _| {}).0;
                text::paste(&mut out, x + 2, y + 2, small, &|px, py| {
                    let i = (py * small + px) * 3;
                    [p.data[i], p.data[i + 1], p.data[i + 2]]
                });
            }
        } else if let Some(t) = content::look::picture(content, name, 256) {
            let t = t.small(256);
            let most = t.width.max(t.height);
            let (w, h) = (small * t.width / most, small * t.height / most);
            text::paste(&mut out, x + 2, y + 2, small, &|px, py| {
                if px >= w || py >= h {
                    return [40; 3];
                }
                let i = (py * t.height / h * t.width + px * t.width / w) * 4;
                [t.data[i], t.data[i + 1], t.data[i + 2]]
            });
        }
        text::write(
            &mut out,
            x as i32 + 4,
            (y + TILE + 1) as i32,
            &(n + 1).to_string(),
        );
    }
    out
}

/// The corners of everything in a model.
pub fn model_box(m: &Model) -> (Vec3, Vec3) {
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in m.vertices.as_chunks::<8>().0 {
        for n in 0..3 {
            low[n] = low[n].min(v[n].into());
            high[n] = high[n].max(v[n].into());
        }
    }
    if low[0] > high[0] {
        return ([0.0; 3], [0.0; 3]);
    }
    (low, high)
}
