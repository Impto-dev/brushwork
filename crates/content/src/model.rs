//! Prop models: MDL (materials), VVD (points) and VTX (triangles), at full detail in their rest pose.

use crate::{bytes, Content};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mesh {
    pub material: String,
    pub start: usize,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// Made to stand still, so the game takes it as `prop_static`.
    pub still: bool,
    /// Says how heavy and breakable it is. Without that the game removes a `prop_physics`.
    pub moves: bool,
    pub meshes: Vec<Mesh>,
    /// Position, normal, texture position: 8 numbers for each point.
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
}

const VERTEX: usize = 48;

impl Model {
    /// `path` is as a map writes it: `models/props_c17/oildrum001.mdl`.
    pub fn load(content: &Content, path: &str, skin: usize) -> Option<Model> {
        let path = path.to_lowercase();
        let stem = path.strip_suffix(".mdl")?;
        let mdl = content.read(&path)?;
        let vvd = content.read(&format!("{stem}.vvd"))?;
        let vtx = [".dx90.vtx", ".dx80.vtx", ".sw.vtx", ".vtx"]
            .iter()
            .find_map(|e| content.read(&format!("{stem}{e}")))?;
        let exists = |name: &str| content.has(&format!("materials/{name}.vmt"));
        parse(&mdl, &vvd, &vtx, skin, &exists)
    }
}

/// Every file a model needs, with its materials for all skins.
pub fn files(content: &Content, path: &str) -> Vec<String> {
    let path = path.to_lowercase().replace('\\', "/");
    let Some((stem, mdl)) = path.strip_suffix(".mdl").zip(content.read(&path)) else {
        return Vec::new();
    };
    let endings = [
        "mdl", "vvd", "phy", "ani", "dx90.vtx", "dx80.vtx", "sw.vtx", "vtx",
    ];
    let mut out: Vec<String> = endings.iter().map(|e| format!("{stem}.{e}")).collect();
    out.retain(|f| content.has(f));
    let exists = |name: &str| content.has(&format!("materials/{name}.vmt"));
    let skins = bytes::size(&mdl, 224).unwrap_or(1).clamp(1, 32);
    let mut names: Vec<String> = (0..skins)
        .filter_map(|s| materials(&mdl, s, &exists))
        .flatten()
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        out.extend(crate::vmt::Material::files(content, &name));
    }
    out
}

/// Has points and triangles. Files with only movements don't.
pub(crate) fn has_shape(content: &Content, path: &str) -> bool {
    let stem = path.strip_suffix(".mdl").unwrap_or(path);
    let has = |e: &str| content.has(&format!("{stem}{e}"));
    has(".vvd") && (has(".dx90.vtx") || has(".dx80.vtx") || has(".sw.vtx") || has(".vtx"))
}

/// The materials of the first skin, without looking at the shape.
pub(crate) fn first_skin(content: &Content, path: &str) -> Option<Vec<String>> {
    let exists = |name: &str| content.has(&format!("materials/{name}.vmt"));
    materials(&content.read(path)?, 0, &exists)
}

fn materials(mdl: &[u8], skin: usize, exists: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let (textures, texture_at) = (bytes::size(mdl, 204)?, bytes::size(mdl, 208)?);
    let (folders, folder_at) = (bytes::size(mdl, 212)?, bytes::size(mdl, 216)?);
    let (slots, skins, skin_at) = (
        bytes::size(mdl, 220)?,
        bytes::size(mdl, 224)?,
        bytes::size(mdl, 228)?,
    );
    let folders: Vec<String> = (0..folders)
        .map_while(|i| bytes::text(mdl, bytes::size(mdl, folder_at + i * 4)?))
        .collect();
    let names: Vec<String> = (0..textures)
        .map_while(|i| {
            let at = texture_at + i * 64;
            let name = bytes::text(mdl, at + bytes::size(mdl, at)?)?;
            let all: Vec<String> = folders
                .iter()
                .filter_map(|f| crate::tidy(&format!("{f}/{name}")))
                .collect();
            Some(
                all.iter()
                    .find(|n| exists(n))
                    .or(all.first())
                    .cloned()
                    .unwrap_or(name),
            )
        })
        .collect();
    let row = if skin < skins { skin } else { 0 };
    (0..slots.min(4096))
        .map(|i| {
            let n = bytes::u16(mdl, skin_at + (row * slots + i) * 2)? as usize;
            Some(names.get(n).cloned().unwrap_or_default())
        })
        .collect()
}

/// Where each full-detail point is in the VVD file.
fn vertex_places(vvd: &[u8]) -> Option<Vec<usize>> {
    if !vvd.starts_with(b"IDSV") {
        return None;
    }
    let count = bytes::size(vvd, 16)?;
    let (fixups, fixup_at) = (bytes::size(vvd, 48)?, bytes::size(vvd, 52)?);
    let start = bytes::size(vvd, 56)?;
    let most = vvd.len() / VERTEX;
    if fixups == 0 {
        return Some((0..count.min(most)).map(|i| start + i * VERTEX).collect());
    }
    let mut out = Vec::new();
    for i in 0..fixups {
        let at = fixup_at + i * 12;
        let (first, n) = (bytes::size(vvd, at + 4)?, bytes::size(vvd, at + 8)?);
        if out.len() + n > most {
            return None;
        }
        out.extend((first..first + n).map(|v| start + v * VERTEX));
    }
    Some(out)
}

fn parse(
    mdl: &[u8],
    vvd: &[u8],
    vtx: &[u8],
    skin: usize,
    exists: &dyn Fn(&str) -> bool,
) -> Option<Model> {
    if !mdl.starts_with(b"IDST") || bytes::u32(vtx, 0)? != 7 {
        return None;
    }
    let materials = materials(mdl, skin, exists)?;
    let places = vertex_places(vvd)?;
    let text = settings(mdl);
    let moves = text.contains("prop_data");
    let mut out = Model {
        still: bytes::u32(mdl, 152)? & 0x10 != 0 && (!moves || allows_static(&text)),
        moves,
        meshes: Vec::new(),
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for part in 0..bytes::size(mdl, 232)? {
        // Each part can have several versions to choose from. The first is the default.
        let m_part = bytes::size(mdl, 236)? + part * 16;
        let x_part = bytes::size(vtx, 32)? + part * 8;
        if bytes::size(mdl, m_part + 4)? == 0 {
            continue;
        }
        let m_model = m_part + bytes::size(mdl, m_part + 12)?;
        let x_model = x_part + bytes::size(vtx, x_part + 4)?;
        let x_lod = x_model + bytes::size(vtx, x_model + 4)?;
        let first_vertex = bytes::size(mdl, m_model + 84)? / VERTEX;
        for mesh in 0..bytes::size(mdl, m_model + 72)? {
            let m_mesh = m_model + bytes::size(mdl, m_model + 76)? + mesh * 116;
            let x_mesh = x_lod + bytes::size(vtx, x_lod + 4)? + mesh * 9;
            let material = bytes::size(mdl, m_mesh)?;
            let mesh_vertex = first_vertex + bytes::size(mdl, m_mesh + 12)?;
            let start = out.indices.len();
            for group in 0..bytes::size(vtx, x_mesh)? {
                let g = x_mesh + bytes::size(vtx, x_mesh + 4)? + group * 25;
                let base = (out.vertices.len() / 8) as u32;
                let points = bytes::size(vtx, g)?;
                let point_at = g + bytes::size(vtx, g + 4)?;
                for i in 0..points {
                    let id = bytes::u16(vtx, point_at + i * 9 + 4)? as usize;
                    let at = *places.get(mesh_vertex + id)?;
                    for n in 0..8 {
                        out.vertices.push(bytes::f32(vvd, at + 16 + n * 4)?);
                    }
                }
                let index_at = g + bytes::size(vtx, g + 12)?;
                for i in 0..bytes::size(vtx, g + 8)? / 3 {
                    let index = |n: usize| {
                        let v = bytes::u16(vtx, index_at + (i * 3 + n) * 2)? as usize;
                        (v < points).then_some(base + v as u32)
                    };
                    // Source lists corners clockwise, the graphics card wants the other way.
                    out.indices.extend([index(0)?, index(2)?, index(1)?]);
                }
            }
            let count = out.indices.len() - start;
            if count > 0 {
                let material = materials.get(material).cloned().unwrap_or_default();
                out.meshes.push(Mesh {
                    material,
                    start,
                    count,
                });
            }
        }
    }
    Some(out)
}

/// Models carry a piece of text with extra settings.
fn settings(mdl: &[u8]) -> String {
    let text = || {
        let at = bytes::u32(mdl, 312)? as usize;
        let long = bytes::u32(mdl, 316)? as usize;
        mdl.get(at..at.checked_add(long)?)
    };
    String::from_utf8_lossy(text().unwrap_or_default()).to_lowercase()
}

/// A model that can be moved may only stand still for good when it says so.
fn allows_static(settings: &str) -> bool {
    let mut words = settings.split(|c: char| c.is_whitespace() || "\"{}\0".contains(c));
    let mut words = words.by_ref().filter(|w| !w.is_empty());
    words.any(|w| w == "allowstatic") && words.next().is_some_and(|w| w != "0")
}
