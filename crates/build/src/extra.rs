//! The compilers can't see Workshop addons. They need the size of every texture and the shape of
//! every static prop, so those files are handed to them, and end up inside the map.

use content::{vmt::Material, Content};
use scene::Scene;
use std::collections::BTreeSet;
use std::path::Path;
use std::{fs, io};

/// Copies what is needed into `folder`. Returns how many files that were.
pub fn collect(scene: &Scene, content: &Content, folder: &Path) -> io::Result<usize> {
    let mut files = BTreeSet::new();
    for m in &scene.materials {
        files.extend(Material::files(content, &m.to_lowercase()));
    }
    let still = |i: &&scene::Item| i.label.eq_ignore_ascii_case("prop_static") && !i.hidden;
    for i in scene.items.iter().filter(still) {
        let stem = i.model.strip_suffix(".mdl").unwrap_or(&i.model);
        let endings = ["mdl", "vvd", "phy", "dx90.vtx", "dx80.vtx", "sw.vtx"];
        files.extend(endings.map(|e| format!("{stem}.{e}")));
    }
    let mut n = 0;
    for name in files.iter().filter_map(|f| content::tidy(f)) {
        let Some(data) = content.read_addon(&name) else {
            continue;
        };
        let to = folder.join(&name);
        fs::create_dir_all(to.parent().unwrap_or(folder))?;
        fs::write(to, data)?;
        n += 1;
    }
    Ok(n)
}
