//! Builds and packs real maps, and has the game's own tools look at the result. Not part of the
//! normal checks: `MAPS="a.vmf" OUT=folder cargo test -p share --test real -- --ignored --nocapture`
use share::{find, pack, Ask, Whose};
use std::sync::atomic::AtomicBool;
use std::{collections::HashSet, env, fs, path::Path, process::Command, time::Instant};

#[test]
#[ignore = "needs maps and takes long"]
fn real_maps() {
    let gmod = content::find_gmod().unwrap();
    let out = env::var("OUT").unwrap();
    let out = Path::new(&out);
    let mut c = content::Content::game(&gmod);
    let packs = content::workshop(&gmod, &out.join("cache"));
    packs.into_iter().for_each(|p| c.add_pack(p));
    let list = |bsp: &Path| {
        let tool = gmod.join("bin/bspzip.exe");
        let said = Command::new(tool).arg("-dir").arg(bsp).output().unwrap();
        String::from_utf8_lossy(&said.stdout).to_string()
    };
    for path in env::var("MAPS").unwrap().split(';') {
        let map = vmf::Document::parse(&fs::read(path).unwrap()).unwrap();
        let name = build::map_name(Some(Path::new(path)));
        let s = build::Settings {
            gmod: &gmod,
            folder: &out.join("build"),
            name: &name,
            full: false,
            anyway: false,
            solid: &HashSet::new(),
        };
        let built = build::build(&map, &c, &s, &AtomicBool::new(false), &|_, _| {}).unwrap();
        for p in &built.problems {
            println!("  {} {}", p.title, p.help);
        }
        let bsp = built.map.unwrap_or_else(|| panic!("{}", built.log));
        let start = Instant::now();
        let uses = find(&map, &scene::build(&map), &c, &name);
        println!(
            "== {name}, embedded {}, looked in {:?}",
            built.packed,
            start.elapsed()
        );
        for g in &uses.groups {
            println!(
                "  {:?} {} [{}] {} KB, {} things",
                g.whose,
                g.name,
                g.what,
                g.size / 1024,
                g.keys.len()
            );
        }
        println!("  missing: {:?}", uses.missing);
        println!("-- inside before\n{}", list(&bsp));
        let theirs = uses.groups.iter().filter(|g| g.whose == Whose::Workshop);
        for with in [Vec::new(), theirs.map(|g| g.id.clone()).collect()] {
            let ask = Ask {
                title: "Try".into(),
                tags: vec![],
                with,
            };
            let folder = out.join(format!("gma{}", ask.with.len()));
            let p = pack(&gmod, &c, &bsp, &uses, &ask, b"", &folder).unwrap();
            println!(
                "-- packed with {:?}: {} KB, {} files, refused {:?}",
                ask.with,
                p.size / 1024,
                p.files.len(),
                p.refused
            );
            let tool = gmod.join("bin/gmad.exe");
            let to = folder.join("back");
            let said = Command::new(tool)
                .args(["extract", "-file"])
                .arg(&p.file)
                .arg("-out")
                .arg(&to)
                .stdin(std::process::Stdio::null())
                .output();
            assert!(said.is_ok());
            println!(
                "-- inside after\n{}",
                list(&to.join(format!("maps/{name}.bsp")))
            );
        }
    }
}
