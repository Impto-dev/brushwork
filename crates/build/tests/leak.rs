//! Holes are found before a build, and the game's compiler agrees.

use build::leak::{self, Fill, Kind};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;
use vmf::Document;

type Box3 = ([f64; 3], [f64; 3]);
const WALL: &str = "BRICK/BRICKWALL001A";

/// A block whose top may be shifted sideways by `lean`.
fn block((a, b): Box3, lean: f64, material: &str) -> String {
    let p = |x: usize, y: usize, z: usize| {
        let at = [[a[0], b[0]][x], [a[1], b[1]][y], [a[2], b[2]][z]];
        format!("({} {} {})", at[0] + lean * z as f64, at[1], at[2])
    };
    let sides = [
        (
            [p(0, 1, 1), p(1, 1, 1), p(1, 0, 1)],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [p(0, 0, 0), p(1, 0, 0), p(1, 1, 0)],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [p(0, 1, 1), p(0, 0, 1), p(0, 0, 0)],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [p(1, 1, 0), p(1, 0, 0), p(1, 0, 1)],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [p(1, 1, 1), p(0, 1, 1), p(0, 1, 0)],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [p(1, 0, 0), p(0, 0, 0), p(0, 0, 1)],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
    ];
    let side = |(p, u, v): &([String; 3], &str, &str)| {
        format!("side\n{{\n\"plane\" \"{}\"\n\"material\" \"{material}\"\n\"uaxis\" \"{u}\"\n\"vaxis\" \"{v}\"\n\"lightmapscale\" \"16\"\n}}\n", p.join(" "))
    };
    let sides: String = sides.iter().map(side).collect();
    format!("solid\n{{\n{sides}}}\n")
}

fn entity(class: &str, rest: &str) -> String {
    format!("entity\n{{\n\"classname\" \"{class}\"\n{rest}}}\n")
}

fn thing(class: &str, at: [i32; 3]) -> String {
    entity(
        class,
        &format!("\"origin\" \"{} {} {}\"\n", at[0], at[1], at[2]),
    )
}

fn text(world: &str, rest: &str) -> String {
    format!("world\n{{\n\"classname\" \"worldspawn\"\n{world}}}\n{rest}")
}

fn doc(text: &str) -> Document {
    Document::parse(text.as_bytes()).unwrap()
}

/// Six walls around a room of 512 by 512 by 256. The wall at x = 512 is last.
fn room() -> [Box3; 6] {
    [
        ([-16.0, -16.0, -16.0], [528.0, 528.0, 0.0]),
        ([-16.0, -16.0, 256.0], [528.0, 528.0, 272.0]),
        ([-16.0, -16.0, 0.0], [0.0, 528.0, 256.0]),
        ([0.0, -16.0, 0.0], [512.0, 0.0, 256.0]),
        ([0.0, 512.0, 0.0], [512.0, 528.0, 256.0]),
        ([512.0, -16.0, 0.0], [528.0, 528.0, 256.0]),
    ]
}

fn world(boxes: &[Box3]) -> String {
    boxes.iter().map(|b| block(*b, 0.0, WALL)).collect()
}

fn find(text: &str) -> leak::Leaks {
    leak::find(&doc(text), &|m| m.starts_with("metal/"), &|| false)
}

#[test]
fn a_closed_room_has_no_holes() {
    let t = text(&world(&room()), &thing("light", [200, 200, 100]));
    assert!(find(&t).holes.is_empty());
    assert!(!leak::is_open(&doc(&t), &|_| false));
}

#[test]
fn a_gap_is_closed_with_a_block_of_its_own_size() {
    let mut all = room().to_vec();
    all.pop();
    all.push(([512.0, -16.0, 0.0], [528.0, 100.0, 256.0]));
    all.push(([512.0, 134.0, 0.0], [528.0, 528.0, 256.0]));
    let light = thing("light", [200, 200, 100]);
    let found = find(&text(&world(&all), &light));
    assert_eq!(found.holes.len(), 1, "{found:?}");
    let h = &found.holes[0];
    assert_eq!(h.kind, Kind::Gap);
    let fill = Fill {
        low: [512.0, 100.0, 0.0],
        high: [528.0, 134.0, 256.0],
        material: WALL.to_lowercase(),
    };
    assert_eq!(h.fill, Some(fill.clone()));
    assert_eq!(h.way[0], [200.0, 200.0, 101.0]);
    all.push((fill.low, fill.high));
    assert!(find(&text(&world(&all), &light)).holes.is_empty());
}

#[test]
fn the_outer_gap_is_closed_and_not_the_door() {
    // A second room behind the wall at x = 512, with a door between them and a gap at its far end.
    let mut all = room().to_vec();
    all.pop();
    all.extend([
        ([512.0, -16.0, 0.0], [528.0, 200.0, 256.0]),
        ([512.0, 260.0, 0.0], [528.0, 528.0, 256.0]),
        ([512.0, 200.0, 108.0], [528.0, 260.0, 256.0]),
        ([528.0, -16.0, -16.0], [1056.0, 528.0, 0.0]),
        ([528.0, -16.0, 256.0], [1056.0, 528.0, 272.0]),
        ([528.0, -16.0, 0.0], [1040.0, 0.0, 256.0]),
        ([528.0, 512.0, 0.0], [1040.0, 528.0, 256.0]),
        ([1040.0, -16.0, 0.0], [1056.0, 528.0, 192.0]),
    ]);
    let found = find(&text(&world(&all), &thing("light", [200, 200, 100])));
    assert_eq!(found.holes.len(), 1, "{found:?}");
    let f = found.holes[0].fill.as_ref().unwrap();
    assert_eq!((f.low[0], f.high[0]), (1040.0, 1056.0));
    assert_eq!((f.low[2], f.high[2]), (192.0, 256.0));
}

#[test]
fn every_gap_is_found() {
    let mut all = room().to_vec();
    all.pop();
    all.remove(0);
    // A slot in the floor and one in the wall.
    all.push(([-16.0, -16.0, -16.0], [300.0, 528.0, 0.0]));
    all.push(([304.0, -16.0, -16.0], [528.0, 528.0, 0.0]));
    all.push(([512.0, -16.0, 0.0], [528.0, 528.0, 250.0]));
    let found = find(&text(&world(&all), &thing("light", [200, 200, 100])));
    let kinds: Vec<_> = found.holes.iter().map(|h| h.kind).collect();
    assert_eq!(kinds, [Kind::Gap, Kind::Gap], "{found:?}");
}

#[test]
fn says_what_only_looks_like_a_wall() {
    let all = room();
    let light = thing("light", [200, 200, 100]);
    let last = block(all[5], 0.0, WALL);
    let detail = entity("func_detail", &last);
    let found = find(&text(&world(&all[..5]), &(light.clone() + &detail)));
    assert_eq!(found.holes.len(), 1, "{found:?}");
    assert_eq!(found.holes[0].kind, Kind::Soft);
    assert_eq!(found.holes[0].class, "func_detail");
    // Part of the world, but not a wall for the game.
    let glass = world(&all[..5]) + &block(all[5], 0.0, "METAL/METALGRATE001A");
    let found = find(&text(&glass, &light));
    assert_eq!(found.holes[0].kind, Kind::Soft);
    assert_eq!(found.holes[0].class, "");
}

#[test]
fn things_outside_are_no_gap() {
    let rest = thing("light", [200, 200, 100])
        + &thing("prop_physics", [900, 200, 100])
        + &thing("prop_static", [900, 300, 100]);
    let found = find(&text(&world(&room()), &rest));
    assert_eq!(found.holes.len(), 1, "{found:?}");
    assert_eq!(found.holes[0].kind, Kind::Outside);
    assert_eq!(found.holes[0].keys.len(), 2);
}

#[test]
fn a_lamp_in_a_wall_is_stuck() {
    let found = find(&text(&world(&room()), &thing("light", [-8, 200, 100])));
    assert_eq!(found.holes.len(), 1, "{found:?}");
    assert_eq!(found.holes[0].kind, Kind::Stuck);
}

/// Tried with the compiler: on the low side of a wall it is in the wall, on the high side not.
#[test]
fn a_thing_exactly_on_a_wall_is_where_the_compiler_says() {
    let all = room();
    for i in 0..3 {
        let low = all.iter().map(|b| b.0[i]).fold(f64::MAX, f64::min);
        let high = all.iter().map(|b| b.1[i]).fold(f64::MIN, f64::max);
        for (at, outside) in [(low, false), (high, true)] {
            let mut p = [200, 200, 100];
            // The compiler lifts everything by one.
            p[i] = at as i32 - i32::from(i == 2);
            let rest = thing("light", [200, 200, 100]) + &thing("prop_static", p);
            let found = find(&text(&world(&all), &rest));
            assert_eq!(!found.holes.is_empty(), outside, "{p:?} {found:?}");
        }
    }
}

#[test]
fn some_things_may_be_outside() {
    let rest = thing("light", [200, 200, 100])
        + &thing("env_cubemap", [900, 200, 100])
        + &thing("info_overlay", [900, 300, 100])
        + &thing("info_no_dynamic_shadow", [900, 400, 100]);
    let found = find(&text(&world(&room()), &rest));
    assert!(found.holes.is_empty(), "{found:?}");
}

/// Numbers that look random but are the same each time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// What the compiler says about a map. Nothing when it could not read it.
fn leaks_for_real(gmod: &Path, name: &str, text: &str) -> Option<bool> {
    let folder = std::env::temp_dir().join(format!("brushwork-leak-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.vmf"), text).unwrap();
    let done = Command::new(gmod.join("bin/win64/vbsp.exe"))
        .current_dir(&folder)
        .args(["-low", "-novconfig", "-threads", "2", "-game"])
        .arg(gmod.join("garrysmod"))
        .arg("a")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).to_string();
    let _ = std::fs::remove_dir_all(folder);
    (said.contains("leaked") || done.status.success()).then(|| said.contains("leaked"))
}

fn random(d: &mut Dice) -> String {
    let mut out = String::new();
    for b in room() {
        // Now and then a wall is missing, too short, moved or leaning.
        let mut b = b;
        let lean = if d.roll(8) == 0 {
            d.roll(5) as f64
        } else {
            0.0
        };
        if d.roll(5) == 0 {
            let i = d.roll(3) as usize;
            b.1[i] -= [0.0, 0.5, 1.0, 4.0, 16.0, 17.0][d.roll(6) as usize];
        }
        if d.roll(60) != 0 {
            out += &block(b, lean, WALL);
        }
    }
    for _ in 0..d.roll(20) {
        let a = [0; 3].map(|_| d.roll(60) as f64 * 9.0 - 20.0);
        let b = [0, 1, 2].map(|i| a[i] + 4.0 + d.roll(20) as f64 * 5.0);
        out += &block((a, b), d.roll(3) as f64 * 7.0, WALL);
    }
    text(&out, &thing("light", [250, 250, 240]))
}

/// `cargo test -p build --test leak -- --ignored --nocapture same_as`
#[test]
#[ignore = "runs the compiler many times"]
fn the_same_as_the_compiler() {
    let gmod = content::find_gmod().unwrap();
    let count: u64 = std::env::var("COUNT").map_or(60, |n| n.parse().unwrap());
    let from: u64 = std::env::var("FROM").map_or(1, |n| n.parse().unwrap());
    let (mut open, mut wrong) = (0, Vec::new());
    for seed in from..from + count {
        let mut d = Dice(seed * 7919 + 13);
        for _ in 0..5 {
            d.roll(2);
        }
        let t = random(&mut d);
        let found = find(&t);
        let ours = !found.holes.is_empty();
        let Some(real) = leaks_for_real(&gmod, &format!("{seed}"), &t) else {
            println!("{seed}: not read");
            continue;
        };
        open += usize::from(real);
        if real != ours {
            if let Ok(folder) = std::env::var("KEEP") {
                std::fs::write(Path::new(&folder).join(format!("w{seed}.vmf")), &t).unwrap();
            }
            wrong.push((seed, real));
        }
    }
    println!("{count} maps, {open} leak, wrong: {wrong:?}");
    // Its own rounding opens a hair-thin crack now and then. We must never cry wolf, though.
    assert!(wrong.iter().all(|(_, real)| *real), "false alarms");
    assert!(wrong.len() as u64 * 40 <= count);
}

#[test]
#[ignore = "needs maps"]
fn real_maps() {
    let gmod = content::find_gmod().unwrap();
    let here = std::env::var("MAPS")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../local-maps").to_string());
    let files = content::Content::game(&gmod);
    for f in std::fs::read_dir(here).unwrap().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        if !name.ends_with(".vmf") {
            continue;
        }
        let bytes = std::fs::read(f.path()).unwrap();
        let map = Document::parse(&bytes).unwrap();
        let start = Instant::now();
        let clear = |m: &str| leak::is_clear(&files, m);
        let open = leak::is_open(&map, &clear);
        let quick = start.elapsed();
        let found = leak::find(&map, &clear, &|| false);
        println!(
            "{name}: open {open} in {quick:?}, {} holes in {:?}",
            found.holes.len(),
            start.elapsed()
        );
        for h in &found.holes {
            println!("   {:?} {} x{} {:?}", h.kind, h.class, h.keys.len(), h.fill);
        }
        println!(
            "   compiler: {:?}",
            leaks_for_real(&gmod, &name, &String::from_utf8_lossy(&bytes))
        );
    }
}

#[test]
#[ignore = "runs the compiler many times"]
fn materials_like_the_compiler() {
    let gmod = content::find_gmod().unwrap();
    let files = content::Content::game(&gmod);
    let all = room();
    let (a, b) = all[5];
    let mut wrong = 0;
    let light = thing("light", [200, 200, 100]);
    for m in [
        "tools/toolsnodraw",
        "tools/toolsblack",
        "tools/toolsskybox",
        "tools/toolsskybox2d",
        "tools/toolsskyfog",
        "tools/toolsclip",
        "tools/toolsplayerclip",
        "tools/toolsinvisible",
        "tools/toolsblocklight",
        "tools/toolsblockbullets",
        "tools/toolsblock_los",
        "tools/toolshint",
        "tools/toolsskip",
        "tools/toolstrigger",
        "tools/toolsareaportal",
        "tools/toolsoccluder",
        "tools/toolsinvisibleladder",
        "tools/toolsfog",
        "tools/toolsnpcclip",
        "tools/toolsinvisiblemetal",
        "tools/toolsblack_noportal",
        "glass/glasswindow001a",
        "metal/metalgrate001a",
        "metal/metalfence001a",
        "nature/water_canals03",
        "brick/brickwall001a",
        "missing/nothing",
    ] {
        let whole = block((a, b), 0.0, m);
        // Only the side that looks out.
        let one = block((a, b), 0.0, WALL).replacen(WALL, m, 1);
        for (how, last) in [("all", whole), ("one", one)] {
            let t = text(&(world(&all[..5]) + &last), &light);
            let ours = leak::is_open(&doc(&t), &|m| leak::is_clear(&files, m));
            let real = leaks_for_real(&gmod, "material", &t);
            if real != Some(ours) {
                wrong += 1;
                println!("{m} {how}: ours {ours}, compiler {real:?}");
            }
        }
    }
    assert_eq!(wrong, 0);
}

/// Two rooms with a doorway. The last wall between them ends where the outer walls are.
fn two_rooms() -> Vec<Box3> {
    vec![
        ([-16.0, -16.0, -16.0], [784.0, 400.0, 0.0]),
        ([-16.0, -16.0, 160.0], [784.0, 400.0, 176.0]),
        ([-16.0, 0.0, 0.0], [0.0, 384.0, 160.0]),
        ([768.0, 0.0, 0.0], [784.0, 384.0, 160.0]),
        ([-16.0, 384.0, 0.0], [784.0, 400.0, 160.0]),
        ([-16.0, -16.0, 0.0], [784.0, 0.0, 160.0]),
        ([400.0, 0.0, 0.0], [416.0, 160.0, 160.0]),
        ([400.0, 224.0, 0.0], [416.0, 384.0, 160.0]),
        ([400.0, 160.0, 112.0], [416.0, 224.0, 160.0]),
    ]
}

#[test]
fn a_whole_missing_wall_is_one_gap() {
    let things = thing("info_player_start", [120, 190, 40]) + &thing("light", [590, 190, 130]);
    assert!(find(&text(&world(&two_rooms()), &things)).holes.is_empty());
    for i in 0..6 {
        let mut all = two_rooms();
        all.remove(i);
        let found = find(&text(&world(&all), &things));
        let kinds: Vec<_> = found.holes.iter().map(|h| (h.kind, &h.fill)).collect();
        assert_eq!(found.holes.len(), 1, "{i}: {kinds:?}");
        let fill = found.holes[0].fill.as_ref().expect("a block");
        println!("{i}: {fill:?}");
        // It stands where the wall was, or right against the ends of the others.
        let (low, high) = two_rooms()[i];
        let axis = (0..3).min_by(|a, b| (high[*a] - low[*a]).total_cmp(&(high[*b] - low[*b])));
        let axis = axis.unwrap();
        assert!(
            fill.low[axis] <= high[axis] && fill.high[axis] >= low[axis],
            "{i}: {fill:?}"
        );
        all.push((fill.low, fill.high));
        assert!(find(&text(&world(&all), &things)).holes.is_empty(), "{i}");
    }
}

mod spots {
    use super::*;
    use build::leak::spots::{self, Spots};

    fn at(world: &str, rest: &str, have: &[[f64; 3]]) -> Spots {
        let map = Document::parse(text(world, rest).as_bytes()).unwrap();
        spots::find(&map, have, &|m| m.starts_with("tools/"), &|| false)
    }

    /// A closed room. `door` leaves a way through its right wall.
    fn closed(x: f64, door: bool) -> String {
        let (a, b) = ([x, 0.0, 0.0], [x + 512.0, 512.0, 256.0]);
        let mut all = vec![
            ([a[0] - 16.0, -16.0, -16.0], [b[0] + 16.0, 528.0, 0.0]),
            ([a[0] - 16.0, -16.0, 256.0], [b[0] + 16.0, 528.0, 272.0]),
            ([a[0] - 16.0, -16.0, 0.0], [b[0] + 16.0, 0.0, 256.0]),
            ([a[0] - 16.0, 512.0, 0.0], [b[0] + 16.0, 528.0, 256.0]),
            ([a[0] - 16.0, 0.0, 0.0], [a[0], 512.0, 256.0]),
        ];
        if door {
            all.push(([b[0], 0.0, 0.0], [b[0] + 16.0, 400.0, 256.0]));
        } else {
            all.push(([b[0], 0.0, 0.0], [b[0] + 16.0, 512.0, 256.0]));
        }
        all.iter().map(|b| block(*b, 0.0, WALL)).collect()
    }

    #[test]
    fn each_room_gets_one() {
        let world = closed(0.0, false) + &closed(1000.0, false);
        let rest = thing("light", [200, 200, 100]) + &thing("light", [1200, 200, 100]);
        let all = at(&world, &rest, &[]);
        assert!(!all.open && all.at.len() == 2, "{all:?}");
        let rooms: Vec<bool> = all.at.iter().map(|p| p[0] > 1000.0).collect();
        assert!(rooms.contains(&true) && rooms.contains(&false), "{all:?}");
        // At eye height and not against a wall.
        assert!(all.at.iter().all(|p| p[2] == 72.0), "{all:?}");
        // One that is there already counts, and then only the other room is left.
        let one = at(&world, &rest, &[[250.0, 250.0, 80.0]]);
        assert_eq!(one.at.len(), 1);
        assert!(one.at[0][0] > 1000.0);
        assert!(at(&world, &rest, &all.at).at.is_empty());
    }

    #[test]
    fn nobody_is_outside_or_in_the_small_sky() {
        let world = closed(0.0, false) + &closed(1000.0, false);
        let sky = thing("light", [200, 200, 100]) + &thing("sky_camera", [1200, 200, 100]);
        let found = at(&world, &sky, &[]);
        assert_eq!(found.at.len(), 1, "{found:?}");
        assert!(found.at[0][0] < 528.0);
        // A room with nothing in it is solid for the compiler.
        assert_eq!(at(&world, &thing("light", [200, 200, 100]), &[]), found);
        let hole = at(&closed(0.0, true), &thing("light", [200, 200, 100]), &[]);
        assert!(hole.open && hole.at.is_empty(), "{hole:?}");
    }
}
