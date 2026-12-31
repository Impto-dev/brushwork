//! Reads glTF 2.0 files, `.glb` and `.gltf`. Blender writes these, and so do most other programs.

use crate::mesh::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use scene::math::*;
use serde_json::Value;
use std::path::Path;

const BROKEN: &str = "This file is damaged or not complete.";
/// Deeper trees of objects than this are a loop.
const DEEPEST: usize = 128;
/// Much more than the game can show.
const MOST: usize = 4_000_000;

type Matrix = [[f64; 4]; 4];

struct File<'a> {
    json: Value,
    /// The data that comes along inside a `.glb`.
    inside: Option<&'a [u8]>,
    folder: Option<&'a Path>,
    buffers: Vec<Vec<u8>>,
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v[name].as_array().map_or(&[], Vec::as_slice)
}

fn size(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}

/// `folder` is where files next to a `.gltf` are.
pub fn read(data: &[u8], folder: Option<&Path>) -> Result<Shape, String> {
    let (json, inside) = if data.starts_with(b"glTF") {
        let part = |at: usize| -> Option<(&[u8], &[u8])> {
            let long = u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
            let end = at.checked_add(8)?.checked_add(long)?;
            Some((data.get(at + 4..at + 8)?, data.get(at + 8..end)?))
        };
        let (kind, json) = part(12).ok_or(BROKEN)?;
        if kind != b"JSON" {
            return Err(BROKEN.into());
        }
        let next = 20 + json.len().next_multiple_of(4);
        (json, part(next).map(|p| p.1))
    } else {
        (data, None)
    };
    let json: Value = serde_json::from_slice(json).map_err(|_| BROKEN)?;
    let needs = list(&json, "extensionsRequired").iter();
    if needs
        .filter_map(Value::as_str)
        .any(|e| e.contains("draco") || e.contains("meshopt") || e.contains("quantization"))
    {
        return Err("This file is compressed. Save it again without compression.".into());
    }
    let mut file = File {
        json,
        inside,
        folder,
        buffers: Vec::new(),
    };
    for b in list(&file.json, "buffers") {
        let data = match b["uri"].as_str() {
            Some(uri) => file.outside(uri)?,
            None => file.inside.ok_or(BROKEN)?.to_vec(),
        };
        file.buffers.push(data);
    }
    file.shape()
}

impl File<'_> {
    /// Data written in the text, or a file beside it. Never anywhere else on the computer.
    fn outside(&self, uri: &str) -> Result<Vec<u8>, String> {
        if let Some(data) = uri.strip_prefix("data:") {
            let text = data.split_once(";base64,").ok_or(BROKEN)?.1;
            return STANDARD.decode(text).map_err(|_| BROKEN.into());
        }
        let name = decode(uri);
        let safe = content::tidy(&name).is_some() && !name.starts_with(['/', '\\']);
        let folder = self.folder.filter(|_| safe).ok_or(BROKEN)?;
        std::fs::read(folder.join(&name))
            .map_err(|_| format!("{name} is missing. It belongs next to the file."))
    }

    fn view(&self, at: usize) -> Option<(&[u8], usize)> {
        let v = list(&self.json, "bufferViews").get(at)?;
        let start = size(&v["byteOffset"]);
        let end = start.checked_add(size(&v["byteLength"]))?;
        let data = self.buffers.get(size(&v["buffer"]))?.get(start..end)?;
        Some((data, size(&v["byteStride"])))
    }

    /// A table of numbers, `wide` in each row.
    fn table(&self, at: &Value, wide: usize) -> Option<Vec<f64>> {
        let a = list(&self.json, "accessors").get(at.as_u64()? as usize)?;
        let rows = size(&a["count"]);
        let kind = size(&a["componentType"]);
        let own = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        if rows > MOST * 3 {
            return None;
        }
        let Some(view) = a["bufferView"].as_u64() else {
            return Some(vec![0.0; rows * wide]);
        };
        let (data, stride) = self.view(view as usize)?;
        let stride = if stride == 0 { own * wide } else { stride };
        let start = size(&a["byteOffset"]);
        let whole = a["normalized"].as_bool() == Some(true);
        let mut out = Vec::with_capacity(rows * wide);
        for r in 0..rows {
            for c in 0..wide {
                let i = r.checked_mul(stride)?.checked_add(start + c * own)?;
                let b = data.get(i..i + own)?;
                let (n, most) = match kind {
                    5120 => (f64::from(b[0] as i8), 127.0),
                    5121 => (f64::from(b[0]), 255.0),
                    5122 => (f64::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                    5123 => (f64::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                    5125 => (f64::from(u32::from_le_bytes(b.try_into().ok()?)), 1.0),
                    _ => (f64::from(f32::from_le_bytes(b.try_into().ok()?)), 1.0),
                };
                out.push(if whole { n / most } else { n });
            }
        }
        out.iter().all(|n| n.is_finite()).then_some(out)
    }

    fn shape(&self) -> Result<Shape, String> {
        let mut out = Shape::default();
        for (i, m) in list(&self.json, "materials").iter().enumerate() {
            let paint = self.paint(m, i, &mut out.notes);
            out.paints.push(paint);
        }
        let nodes = list(&self.json, "nodes");
        let scene = &list(&self.json, "scenes").get(size(&self.json["scene"]));
        let roots: Vec<usize> = match scene {
            Some(s) => list(s, "nodes").iter().map(size).collect(),
            None => (0..nodes.len()).collect(),
        };
        let mut plain = None;
        let mut todo: Vec<(usize, Matrix, usize)> =
            roots.into_iter().rev().map(|n| (n, ONE, 0)).collect();
        while let Some((n, above, depth)) = todo.pop() {
            let Some(node) = nodes.get(n).filter(|_| depth < DEEPEST) else {
                continue;
            };
            let m = times(&above, &matrix(node));
            let children = list(node, "children").iter().rev();
            todo.extend(children.map(|c| (size(c), m, depth + 1)));
            let Some(mesh) = node["mesh"].as_u64() else {
                continue;
            };
            let mesh = list(&self.json, "meshes")
                .get(mesh as usize)
                .ok_or(BROKEN)?;
            let name = node["name"].as_str().or(mesh["name"].as_str());
            let mut object = Object {
                name: name.unwrap_or("Part").into(),
                tris: Vec::new(),
            };
            for p in list(mesh, "primitives") {
                self.triangles(p, &m, &mut object, &mut out.paints, &mut plain)?;
            }
            if out.count() + object.tris.len() > MOST {
                return Err("This model has far too many triangles for the game.".into());
            }
            if !object.tris.is_empty() {
                out.objects.push(object);
            }
        }
        Ok(out)
    }

    fn triangles(
        &self,
        p: &Value,
        m: &Matrix,
        out: &mut Object,
        paints: &mut Vec<Paint>,
        plain: &mut Option<usize>,
    ) -> Result<(), String> {
        // Loose points and lines have no surface.
        if p["mode"].as_u64().unwrap_or(4) != 4 {
            return Ok(());
        }
        let has = &p["attributes"];
        let at = self.table(&has["POSITION"], 3).ok_or(BROKEN)?;
        let normals = self.table(&has["NORMAL"], 3);
        let paint = match p["material"].as_u64() {
            Some(n) => n as usize,
            None => *plain.get_or_insert_with(|| {
                paints.push(Paint::plain("plain"));
                paints.len() - 1
            }),
        };
        let texture = &list(&self.json, "materials").get(paint);
        let texture = texture.map(|m| &m["pbrMetallicRoughness"]["baseColorTexture"]);
        let moved = texture.map(|t| &t["extensions"]["KHR_texture_transform"]);
        let set = moved.and_then(|t| t["texCoord"].as_u64());
        let set = set
            .or(texture.and_then(|t| t["texCoord"].as_u64()))
            .unwrap_or(0);
        let uvs = self.table(&has[format!("TEXCOORD_{set}")], 2);
        let two = |v: &Value, or: f64| [0, 1].map(|i| v[i].as_f64().unwrap_or(or));
        let (by, grow, turn) = moved.map_or(([0.0; 2], [1.0; 2], 0.0), |t| {
            (
                two(&t["offset"], 0.0),
                two(&t["scale"], 1.0),
                t["rotation"].as_f64().unwrap_or(0.0),
            )
        });
        let points = at.len() / 3;
        let index: Vec<usize> = if p["indices"].is_null() {
            (0..points).collect()
        } else {
            let table = self.table(&p["indices"], 1).ok_or(BROKEN)?;
            table.into_iter().map(|n| n as usize).collect()
        };
        let normal_matrix = [
            [m[0][0], m[0][1], m[0][2]],
            [m[1][0], m[1][1], m[1][2]],
            [m[2][0], m[2][1], m[2][2]],
        ];
        let mirrored = dot(normal_matrix[0], cross(normal_matrix[1], normal_matrix[2])) < 0.0;
        let turned = [
            cross(normal_matrix[1], normal_matrix[2]),
            cross(normal_matrix[2], normal_matrix[0]),
            cross(normal_matrix[0], normal_matrix[1]),
        ];
        let sign = if mirrored { -1.0 } else { 1.0 };
        for t in index.as_chunks::<3>().0 {
            let mut t = [t[0], t[1], t[2]];
            if t.iter().any(|i| *i >= points) {
                return Err(BROKEN.into());
            }
            if mirrored {
                t.swap(1, 2);
            }
            let three = |all: &[f64], i: usize| [all[i * 3], all[i * 3 + 1], all[i * 3 + 2]];
            let mut tri = Tri {
                at: t.map(|i| {
                    let p = three(&at, i);
                    stand([0, 1, 2].map(|r| dot([m[r][0], m[r][1], m[r][2]], p) + m[r][3]))
                }),
                normal: [[0.0; 3]; 3],
                uv: t.map(
                    |i| match uvs.as_ref().and_then(|u| u.get(i * 2..i * 2 + 2)) {
                        Some(u) => {
                            let (s, c) = turn.sin_cos();
                            let (x, y) = (u[0] * grow[0], u[1] * grow[1]);
                            [x * c + y * s + by[0], y * c - x * s + by[1]]
                        }
                        None => [0.0; 2],
                    },
                ),
                paint,
            };
            let Some(flat) = unit(tri.cross()) else {
                continue;
            };
            let own = normals.as_ref().filter(|n| n.len() == at.len());
            tri.normal = t.map(|i| {
                let n = own.map(|n| three(n, i));
                let n = n.and_then(|n| unit(mul(turned.map(|r| dot(r, n)), sign)));
                n.map_or(flat, stand)
            });
            out.tris.push(tri);
        }
        Ok(())
    }

    fn paint(&self, m: &Value, i: usize, notes: &mut Vec<String>) -> Paint {
        let name = m["name"]
            .as_str()
            .map_or(format!("material_{i}"), String::from);
        let base = &m["pbrMetallicRoughness"];
        // The file keeps the amount of light. People see that differently.
        let seen = |n: f64| {
            if n <= 0.0031308 {
                n * 12.92
            } else {
                1.055 * n.powf(1.0 / 2.4) - 0.055
            }
        };
        let factor = [0, 1, 2, 3].map(|c| {
            base["baseColorFactor"][c]
                .as_f64()
                .unwrap_or(1.0)
                .clamp(0.0, 1.0)
        });
        let texture = base["baseColorTexture"]["index"].as_u64();
        let image = texture.and_then(|t| {
            let t = list(&self.json, "textures").get(t as usize)?;
            let webp = t["extensions"]["EXT_texture_webp"]["source"].as_u64();
            t["source"].as_u64().or(webp)
        });
        let picture = image.and_then(|i| {
            let i = list(&self.json, "images").get(i as usize)?;
            match i["uri"].as_str() {
                Some(uri) => self.outside(uri).ok(),
                None => Some(self.view(size(&i["bufferView"]))?.0.to_vec()),
            }
        });
        if texture.is_some() && picture.is_none() {
            notes.push(format!("The picture of {name} is missing."));
        }
        let see = match m["alphaMode"].as_str() {
            Some("MASK") => See::Holes,
            Some("BLEND") => See::Through,
            _ => See::Solid,
        };
        Paint {
            name,
            color: [seen(factor[0]), seen(factor[1]), seen(factor[2]), factor[3]],
            picture,
            see,
            two_sided: m["doubleSided"].as_bool().unwrap_or(false),
        }
    }
}

/// These files have Y up. The game and Blender have Z up.
pub fn stand([x, y, z]: Vec3) -> Vec3 {
    [x, -z, y]
}

fn decode(uri: &str) -> String {
    let mut out = Vec::new();
    let b = uri.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|_| b[i] == b'%');
        let hex = hex.and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(n) => {
                out.push(n);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into()
}

const ONE: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    a.map(|row| [0, 1, 2, 3].map(|c| (0..4).map(|i| row[i] * b[i][c]).sum()))
}

fn matrix(node: &Value) -> Matrix {
    let n = |v: &Value, i: usize, or: f64| v[i].as_f64().unwrap_or(or);
    let whole = &node["matrix"];
    if whole.is_array() {
        return [0, 1, 2, 3].map(|r| [0, 1, 2, 3].map(|c| n(whole, c * 4 + r, 0.0)));
    }
    let (t, r, s) = (&node["translation"], &node["rotation"], &node["scale"]);
    let (x, y, z, w) = (n(r, 0, 0.0), n(r, 1, 0.0), n(r, 2, 0.0), n(r, 3, 1.0));
    let s = [n(s, 0, 1.0), n(s, 1, 1.0), n(s, 2, 1.0)];
    let turn = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    let mut out = ONE;
    for i in 0..3 {
        for c in 0..3 {
            out[i][c] = turn[i][c] * s[c];
        }
        out[i][3] = n(t, i, 0.0);
    }
    out
}
