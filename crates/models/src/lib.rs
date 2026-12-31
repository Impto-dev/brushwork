//! Brings models from Blender and other programs into the game.
//!
//! A file becomes a [`Shape`], the game's own compiler makes a prop out of it, and the results go
//! into a folder of ours. The game never looks there: maps carry the models they use inside.

pub mod blender;
pub mod brushes;
mod gltf;
mod library;
mod make;
mod mesh;
mod obj;
mod split;
mod texture;

pub use library::{place, stamp, Card, Library, With};
pub use make::{
    base, blocks, bumps, make, plain, sized, Bump, Job, Ladder, Made, Settings, Use, SOUNDS,
};
pub use mesh::{Object, Paint, See, Shape, Tri};
pub use split::Hull;
pub use texture::small;

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::{collections::HashSet, fs};

/// The kinds of file that can be read. The first two need Blender.
pub const KINDS: [&str; 5] = ["blend", "fbx", "glb", "gltf", "obj"];

pub fn is_model(file: &Path) -> bool {
    let kind = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    KINDS.contains(&kind.as_str())
}

/// Reads any kind of model.
pub fn read(file: &Path, work: &Path, stop: &AtomicBool) -> Result<Shape, String> {
    let kind = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let data = || fs::read(file).map_err(|e| format!("{name} could not be read. {e}"));
    let folder = file.parent();
    let mut shape = match kind.as_str() {
        "blend" | "fbx" => {
            data()?;
            let (glb, notes) = blender::open(file, work, stop)?;
            let mut shape = gltf::read(&glb, None)?;
            shape.notes.splice(0..0, notes);
            shape
        }
        "glb" | "gltf" => gltf::read(&data()?, folder)?,
        "obj" => obj::read(&String::from_utf8_lossy(&data()?), folder)?,
        _ => return Err(format!("{name} is not a model Brushwork can read. It can read .blend, .glb, .gltf, .fbx and .obj.")),
    };
    if shape.objects.is_empty() {
        return Err(format!(
            "There is nothing in {name} that can be seen. Hidden things don't come along."
        ));
    }
    // What each object becomes is kept by name.
    let mut names = HashSet::new();
    for o in &mut shape.objects {
        let first = o.name.clone();
        let mut n = 2;
        while !names.insert(o.name.clone()) {
            o.name = format!("{first} {n}");
            n += 1;
        }
    }
    Ok(shape)
}
