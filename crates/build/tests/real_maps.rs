//! Builds real maps, to see how the compilers' messages read. Not part of the normal checks:
//! `MAPS="a.vmf;b.vmf" cargo test -p build --test real_maps -- --ignored --nocapture`
use std::sync::atomic::AtomicBool;
use std::{collections::HashSet, env, fs, path::Path, time::Instant};

#[test]
#[ignore = "needs maps and takes long"]
fn real_maps() {
    let gmod = content::find_gmod().unwrap();
    let mut c = content::Content::game(&gmod);
    let folder = env::temp_dir().join(format!("gme-real-{}", std::process::id()));
    let packs = content::workshop(&gmod, &folder.join("cache"));
    packs.into_iter().for_each(|p| c.add_pack(p));
    let solid: HashSet<String> = content::fgd::load(&gmod)
        .into_iter()
        .filter(|c| c.solid)
        .map(|c| c.name.to_lowercase())
        .collect();
    for path in env::var("MAPS").unwrap().split(';') {
        let map = vmf::Document::parse(&fs::read(path).unwrap()).unwrap();
        let name = build::map_name(Some(Path::new(path)));
        let s = build::Settings {
            gmod: &gmod,
            folder: &folder.join("build"),
            name: &name,
            full: false,
            anyway: false,
            solid: &solid,
        };
        let t = Instant::now();
        let out = build::build(&map, &c, &s, &AtomicBool::new(false), &|_, _| {}).unwrap();
        println!(
            "== {name}: {:?}, finished: {}, packed {}, leak {} points",
            t.elapsed(),
            out.map.is_some(),
            out.packed,
            out.leak.len()
        );
        for p in &out.problems {
            println!("  {:?} {} [{}] {}", p.level, p.title, p.keys.len(), p.help);
        }
    }
    fs::remove_dir_all(folder).unwrap();
}
