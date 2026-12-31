//! How full a map is, before and after a build.

use build::room::{self, By, Count, What};
use std::path::Path;
use std::time::Instant;
use vmf::Document;

/// A block with its corner at `at`.
fn block(at: [i32; 3], size: [i32; 3], material: &str) -> String {
    let [a, b, c] = at;
    let [x, y, z] = [a + size[0], b + size[1], c + size[2]];
    let sides = [
        (
            [[a, y, z], [x, y, z], [x, b, z]],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [[a, b, c], [x, b, c], [x, y, c]],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [[a, y, z], [a, b, z], [a, b, c]],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [[x, y, c], [x, b, c], [x, b, z]],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [[x, y, z], [a, y, z], [a, y, c]],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [[x, b, c], [a, b, c], [a, b, z]],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
    ];
    let side = |(p, u, v): &([[i32; 3]; 3], &str, &str)| {
        let p: Vec<String> = p
            .iter()
            .map(|p| format!("({} {} {})", p[0], p[1], p[2]))
            .collect();
        format!("side\n{{\n\"plane\" \"{}\"\n\"material\" \"{material}\"\n\"uaxis\" \"{u}\"\n\"vaxis\" \"{v}\"\n\"lightmapscale\" \"16\"\n}}\n", p.join(" "))
    };
    let sides: String = sides.iter().map(side).collect();
    format!("solid\n{{\n{sides}}}\n")
}

fn map(world: &str, rest: &str) -> Document {
    let text = format!("world\n{{\n\"classname\" \"worldspawn\"\n{world}}}\n{rest}");
    Document::parse(text.as_bytes()).unwrap()
}

fn used(all: &[Count], what: What) -> Option<usize> {
    all.iter().find(|c| c.what == what).map(|c| c.used)
}

const WALL: &str = "BRICK/BRICKWALL001A";

#[test]
fn everything_is_counted_once() {
    // Two blocks side by side share four corners. The third is alone.
    let world = block([0, 0, 0], [64, 64, 64], WALL)
        + &block([64, 0, 0], [64, 64, 64], WALL)
        + &block([900, 0, 0], [512, 64, 64], "TOOLS/TOOLSNODRAW")
        + &block([5000, 0, 0], [64, 64, 64], "TOOLS/TOOLSHINT");
    let door = format!(
        "entity\n{{\n\"classname\" \"func_door\"\n{}}}\n",
        block([2000, 0, 0], [8, 64, 96], WALL)
    );
    let detail = format!(
        "entity\n{{\n\"classname\" \"func_detail\"\n{}}}\n",
        block([3000, 0, 0], [300, 64, 96], WALL)
    );
    let points = "entity\n{\n\"classname\" \"light\"\n}\n\
        entity\n{\n\"classname\" \"light\"\n\"targetname\" \"lamp\"\n}\n\
        entity\n{\n\"classname\" \"light_spot\"\n\"targetname\" \"Lamp\"\n}\n\
        entity\n{\n\"classname\" \"prop_dynamic\"\n\"model\" \"a.mdl\"\n}\n\
        entity\n{\n\"classname\" \"prop_dynamic\"\n\"targetname\" \"b\"\n}\n\
        entity\n{\n\"classname\" \"info_node\"\n}\n\
        entity\n{\n\"classname\" \"prop_static\"\n}\n";
    let room = room::look(&map(&world, &(door + &detail + points)));
    let get = |what| used(&room.counts, what).unwrap();
    assert_eq!(get(What::Corners), 12 + 8 + 8 + 8);
    assert_eq!(get(What::Faces), 6 * 4);
    assert_eq!(get(What::Brushes), 6);
    assert_eq!(get(What::Models), 2);
    assert_eq!(get(What::Switched), 1);
    assert_eq!(get(What::StaticProps), 1);
    // The door, two lamps that switch and two props.
    assert_eq!(get(What::Live), 5);
    assert_eq!(get(What::Entities), 10);
    assert_eq!(used(&room.counts, What::Portals), None);
    // They touch, so they stay together.
    assert_eq!(room.small.iter().map(Vec::len).collect::<Vec<_>>(), [2]);
    assert_eq!(room.idle.len(), 1);
    let things: Vec<_> = room.groups.iter().filter(|g| g.by == By::Thing).collect();
    // The two that touch are one thing, the detail is another. A door is not.
    let sizes: Vec<_> = things.iter().map(|g| (g.count, g.corners)).collect();
    assert_eq!(sizes, [(2, 12), (1, 8)]);
    assert!(things
        .iter()
        .all(|g| g.prop && g.name == "brick/brickwall001a"));
}

#[test]
fn a_railing_is_one_thing() {
    let bar = block([0, 0, 48], [2000, 4, 4], WALL);
    let posts: String = (0..100)
        .map(|n| block([n * 20, 0, 0], [4, 4, 48], WALL))
        .collect();
    // Another texture has to touch it.
    let other = block([0, 10, 0], [4, 4, 48], "BRICK/BRICKWALL002A");
    let room = room::look(&map(&(bar + &posts + &other), ""));
    let things: Vec<_> = room.groups.iter().filter(|g| g.by == By::Thing).collect();
    let sizes: Vec<_> = things.iter().map(|g| (g.count, g.prop)).collect();
    assert_eq!(sizes, [(101, true), (1, true)]);
}

#[test]
fn the_games_own_numbers_are_read() {
    let text = "Object names       Objects/Maxobjs  Memory / Maxmem  Fullness \n\
        models                   1/4096           48/196608   ( 0.0%) \n\
        dispinfos             2100/0          369600/0        ( 0.0%) \n\
        waterindices            12/65536          24/131072   ( 0.0%) \n\
        LDR lightdata         [variable]       15316/0        ( 0.0%) \n\
        static prop count        7/16384           0/0        ( 0.0%) \n\
        something new            7/9               0/0        ( 0.0%) \n";
    let all: Vec<_> = room::read(text)
        .iter()
        .map(|c| (c.what, c.used, c.most))
        .collect();
    assert_eq!(
        all,
        [
            (What::Models, 1, 4096),
            (What::Land, 2100, 16384),
            (What::Joins, 12, 65536),
            (What::StaticProps, 7, 16384),
        ]
    );
}

/// The estimate next to what the game counts, for maps in `local-maps`.
/// `cargo test -p build --test room -- --ignored --nocapture`
#[test]
#[ignore = "needs maps and takes long"]
fn real_maps() {
    let gmod = content::find_gmod().unwrap();
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-maps");
    let only = std::env::var("MAP").unwrap_or_default();
    for f in std::fs::read_dir(here).unwrap().flatten() {
        let name = f.path().file_stem().unwrap().to_string_lossy().to_string();
        if !name.contains(&only) {
            continue;
        }
        let map = Document::parse(&std::fs::read(f.path()).unwrap()).unwrap();
        let start = Instant::now();
        let guess = room::look(&map);
        println!("\n{name}: looked in {:?}", start.elapsed());
        let folder = std::env::temp_dir().join(format!("brushwork-room-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(f.path(), folder.join(format!("{name}.vmf"))).unwrap();
        // Only the first step, because the others don't change the numbers.
        let done = std::process::Command::new(gmod.join("bin/win64/vbsp.exe"))
            .current_dir(&folder)
            .args(["-low", "-novconfig", "-threads", "2", "-game"])
            .arg(gmod.join("garrysmod"))
            .arg(&name)
            .output()
            .unwrap();
        println!("{} after {:?}", done.status, start.elapsed());
        let counted = room::counted(&gmod, &folder, &name);
        for c in &counted {
            println!(
                "{:?}: {:?} guessed, {} counted of {}",
                c.what,
                used(&guess.counts, c.what),
                c.used,
                c.most
            );
        }
        for g in guess.groups.iter().filter(|g| g.by == By::Thing).take(5) {
            println!("  {} x{}: {} corners", g.name, g.count, g.corners);
        }
        let props = guess.groups.iter().filter(|g| g.prop).count();
        println!("  {props} can be props");
        println!("  small {}, idle {}", guess.small.len(), guess.idle.len());
        assert!(!counted.is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }
}
