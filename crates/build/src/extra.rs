//! The compilers can't see Workshop addons. They need the size of every texture and the shape of
//! every static prop, so those files are handed to them, and end up inside the map.

use content::{
    vmt::{is_setting, sky, Material},
    Content, Origin,
};
use scene::Scene;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{fs, io};
use vmf::Document;

/// The game folder for the compilers. They don't know the games ticked in the game's menu, only
/// those in `mount.cfg`, and that file is the player's. So with other games they get a small
/// folder of their own, with a list that has everything.
pub fn game(gmod: &Path, content: &Content, work: &Path) -> io::Result<PathBuf> {
    let real = gmod.join("garrysmod");
    if content.games().is_empty() {
        return Ok(real);
    }
    let own = work.join("game");
    fs::create_dir_all(own.join("cfg"))?;
    fs::copy(real.join("gameinfo.txt"), own.join("gameinfo.txt"))?;
    for file in ["bin", "bin/win64"].map(|b| format!("{b}/game_shader_generic_garrysmod.dll")) {
        if real.join(&file).is_file() {
            fs::create_dir_all(own.join(&file).parent().unwrap_or(&own))?;
            fs::copy(real.join(&file), own.join(&file))?;
        }
    }
    let addons = fs::read_dir(real.join("addons"));
    let mut folders: Vec<PathBuf> = addons
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    folders.retain(|f| f.is_dir());
    folders.push(real);
    folders.extend(content.games().iter().map(|(_, f)| f.clone()));
    let lines = folders.iter().enumerate();
    let lines: String = lines
        .map(|(i, f)| format!("\t\"{i}\" \"{}\"\n", f.display()))
        .collect();
    fs::write(
        own.join("cfg/mount.cfg"),
        format!("\"mountcfg\"\n{{\n{lines}}}\n"),
    )?;
    Ok(own)
}

/// Copies what is needed into `folder`. `name` is what the finished map is called. Returns how
/// many files that were.
pub fn collect(
    map: &Document,
    scene: &Scene,
    content: &Content,
    name: &str,
    folder: &Path,
) -> io::Result<usize> {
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
    let carried = |file: &str| {
        let origin = content.origin(file);
        matches!(origin, Some(Origin::Model | Origin::Map(_)))
    };
    // Only maps carry models made from somebody's own files or taken out of another map, so
    // whatever kind of thing they are.
    let shown = scene
        .items
        .iter()
        .filter(|i| !i.hidden && !i.model.is_empty());
    for model in shown
        .map(|i| i.model.to_lowercase())
        .collect::<BTreeSet<_>>()
    {
        if carried(&model) {
            files.extend(content::model::files(content, &model));
        }
    }
    let seen = scene.items.iter().filter(|i| !i.hidden);
    let named = content.named(
        name,
        seen.flat_map(|i| {
            i.values
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str(), i.key))
        }),
    );
    files.extend(named.particles.into_keys().filter(|f| carried(f)));
    for m in named.materials.keys() {
        if carried(&format!("materials/{m}.vmt")) {
            files.extend(Material::files(content, m));
        }
    }
    // The compiler has to know what is stuck on a wall. Other things only need it in the game.
    let world = map.blocks("world").flat_map(|w| w.pairs());
    let world: Vec<(String, String)> = world.collect();
    let all = scene.items.iter().flat_map(|i| &i.values);
    for (k, v) in all.chain(&world) {
        let v = v.trim().to_lowercase().replace('\\', "/");
        let plain = v.strip_suffix(".vmt").or(v.strip_suffix(".spr"));
        let name = plain.unwrap_or(&v).trim_start_matches("materials/");
        let stuck = k.eq_ignore_ascii_case("material");
        let named = (plain.is_some() || is_setting(k)) && !name.is_empty();
        if named && (stuck || carried(&format!("materials/{name}.vmt"))) {
            files.extend(Material::files(content, name));
        }
        if k.eq_ignore_ascii_case("skyname") {
            for side in sky(&v) {
                if carried(&format!("materials/{side}.vmt")) {
                    files.extend(Material::files(content, &side));
                }
            }
        }
    }
    let settings = scene.items.iter().flat_map(|i| &i.values);
    for value in settings.map(|(_, v)| v).chain(named.sounds.keys()) {
        let value = value.trim_start_matches(|c: char| "*#@><^)(}$!?&~`+%".contains(c));
        let sound = format!("sound/{}", value.to_lowercase());
        if [".wav", ".mp3", ".ogg"].iter().any(|e| sound.ends_with(e)) && carried(&sound) {
            files.insert(sound);
        }
    }
    let mut n = 0;
    let mut put = |name: &str, data: Vec<u8>| {
        let to = folder.join(name);
        fs::create_dir_all(to.parent().unwrap_or(folder))?;
        n += 1;
        fs::write(to, data)
    };
    for (name, data) in named.scripts {
        put(&name, data)?;
    }
    for name in files.iter().filter_map(|f| content::tidy(f)) {
        let Some(data) = content.read_addon(&name) else {
            continue;
        };
        put(&name, data)?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_games_are_listed_for_the_compilers() {
        let f = std::env::temp_dir().join(format!("brushwork-games-{}", std::process::id()));
        let put = |path: &str, data: &str| {
            let to = f.join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, data).unwrap();
        };
        put("GarrysMod/garrysmod/gameinfo.txt", "info");
        let (gmod, work) = (f.join("GarrysMod"), f.join("work"));
        let real = gmod.join("garrysmod");
        // Nothing changes for somebody without other games.
        assert_eq!(game(&gmod, &Content::game(&gmod), &work).unwrap(), real);
        put("GarrysMod/garrysmod/addons/mine/materials/a.vmt", "");
        put("Other/zz_other/gameinfo.txt", "");
        put(
            "GarrysMod/garrysmod/cfg/mountdepots.txt",
            "\"gamedepotsystem\" { \"zz_other\" \"1\" }",
        );
        let own = game(&gmod, &Content::game(&gmod), &work).unwrap();
        assert_eq!(own, work.join("game"));
        assert!(own.join("gameinfo.txt").is_file());
        let list = fs::read_to_string(own.join("cfg/mount.cfg")).unwrap();
        let at = |p: PathBuf| list.find(&format!("\"{}\"", p.display())).unwrap();
        let (addon, other) = (
            at(real.join("addons").join("mine")),
            at(f.join("Other").join("zz_other")),
        );
        assert!(addon < at(real) && at(gmod.join("garrysmod")) < other);
        fs::remove_dir_all(f).unwrap();
    }
}
