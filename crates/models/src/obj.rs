//! Reads Wavefront files, `.obj`, with the colours from the `.mtl` next to them.

use crate::gltf::stand;
use crate::mesh::*;
use scene::math::*;
use std::collections::HashMap;
use std::path::Path;

const MOST: usize = 4_000_000;

pub fn read(text: &str, folder: Option<&Path>) -> Result<Shape, String> {
    let mut out = Shape::default();
    let (mut at, mut uvs, mut normals) = (Vec::new(), Vec::new(), Vec::new());
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut paint = None;
    let mut object = Object {
        name: "Part".into(),
        tris: Vec::new(),
    };
    let done = |o: Object, out: &mut Shape| {
        if !o.tris.is_empty() {
            out.objects.push(o);
        }
    };
    let mut total = 0;
    for line in text.lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match word {
            "v" => at.push(vec3(rest).ok_or("A point in this file is not complete.")?),
            "vn" => normals.push(vec3(rest).unwrap_or([0.0, 0.0, 1.0])),
            "vt" => {
                let n = numbers(rest);
                uvs.push([
                    n.first().copied().unwrap_or(0.0),
                    1.0 - n.get(1).copied().unwrap_or(0.0),
                ]);
            }
            "o" => {
                let next = Object {
                    name: rest.into(),
                    tris: Vec::new(),
                };
                done(std::mem::replace(&mut object, next), &mut out);
            }
            "mtllib" => {
                let file = folder.filter(|_| content::tidy(rest).is_some());
                let text = file.and_then(|f| std::fs::read(f.join(rest)).ok());
                match text {
                    Some(t) => library(&String::from_utf8_lossy(&t), folder, &mut out, &mut names),
                    None => out
                        .notes
                        .push(format!("{rest} is missing, so there are no colours.")),
                }
            }
            "usemtl" => {
                paint = Some(*names.entry(rest.into()).or_insert_with(|| {
                    out.paints.push(Paint::plain(rest));
                    out.paints.len() - 1
                }));
            }
            "f" => {
                let spot = |text: &str, n: usize| -> Option<usize> {
                    let i: i64 = text.parse().ok()?;
                    let i = if i < 0 { n as i64 + i } else { i - 1 };
                    usize::try_from(i).ok().filter(|i| *i < n)
                };
                let mut corners = Vec::new();
                for c in rest.split_whitespace() {
                    let mut c = c.split('/');
                    let p = spot(c.next().unwrap_or_default(), at.len());
                    let uv = c.next().and_then(|t| spot(t, uvs.len()));
                    let n = c.next().and_then(|t| spot(t, normals.len()));
                    corners.push((
                        p.ok_or("A side in this file uses a point that is not there.")?,
                        uv,
                        n,
                    ));
                }
                let paint = *paint.get_or_insert_with(|| {
                    out.paints.push(Paint::plain("plain"));
                    out.paints.len() - 1
                });
                for i in 2..corners.len() {
                    let three = [corners[0], corners[i - 1], corners[i]];
                    let mut tri = Tri {
                        at: three.map(|c| stand(at[c.0])),
                        normal: [[0.0; 3]; 3],
                        uv: three.map(|c| c.1.map_or([0.0; 2], |i| uvs[i])),
                        paint,
                    };
                    let Some(flat) = unit(tri.cross()) else {
                        continue;
                    };
                    tri.normal = three.map(|c| {
                        let n = c.2.and_then(|i| unit(normals[i]));
                        n.map_or(flat, stand)
                    });
                    object.tris.push(tri);
                    total += 1;
                }
                if total > MOST {
                    return Err("This model has far too many triangles for the game.".into());
                }
            }
            _ => {}
        }
    }
    done(object, &mut out);
    Ok(out)
}

fn library(text: &str, folder: Option<&Path>, out: &mut Shape, names: &mut HashMap<String, usize>) {
    let mut now = None;
    for line in text.lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        if word == "newmtl" {
            names.insert(rest.into(), out.paints.len());
            now = Some(out.paints.len());
            out.paints.push(Paint::plain(rest));
        }
        let Some(p) = now.map(|n| &mut out.paints[n]) else {
            continue;
        };
        match word {
            "Kd" => {
                if let Some(c) = vec3(rest) {
                    p.color = [c[0], c[1], c[2], p.color[3]];
                }
            }
            "d" => {
                p.color[3] = numbers(rest).first().copied().unwrap_or(1.0);
                if p.color[3] < 0.99 {
                    p.see = See::Through;
                }
            }
            "map_Kd" => {
                // Options such as `-s 1 1 1` can stand in front of the name.
                let name = rest.rsplit(['/', '\\']).next().unwrap_or(rest);
                let name = if rest.starts_with('-') {
                    name.split_whitespace().last().unwrap_or(name)
                } else {
                    name
                };
                let tries = [rest, name];
                let file = tries
                    .iter()
                    .find_map(|n| std::fs::read(folder?.join(n)).ok());
                match file {
                    Some(data) => {
                        p.picture = Some(data);
                        p.color = [1.0, 1.0, 1.0, p.color[3]];
                    }
                    None => out.notes.push(format!("{name} is missing.")),
                }
            }
            _ => {}
        }
    }
}
