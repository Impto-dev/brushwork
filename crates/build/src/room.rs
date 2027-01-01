//! How full a map is. The game allows only so many of each thing, and the compilers say so late.
//!
//! Before a build the numbers are counted in the map, which is close. After one, the game's own
//! `vbspinfo` says what is really in the finished map. The most of each was tried out with the
//! compilers of December 2026: many guides still have older, lower numbers.

use crate::fit::Piece;
use scene::brush;
use scene::math::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use vmf::{Block, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    Corners,
    Joins,
    Faces,
    Portals,
    Planes,
    Live,
    Brushes,
    Sides,
    Entities,
    Models,
    Land,
    Placements,
    Textures,
    Overlays,
    StaticProps,
    Switched,
    Areas,
    Cubemaps,
}

use What::*;

/// The most of each, and what `vbspinfo` calls it.
const MOST: &[(What, usize, &str)] = &[
    (Corners, 65_536, "vertexes"),
    // The compiler keeps these together with those of water.
    (Joins, 65_536, "waterindices"),
    (Faces, 65_536, "faces"),
    (Portals, 32_768, ""),
    (Planes, 65_536, "planes"),
    (Live, 8_192, ""),
    (Brushes, 65_535, "brushes"),
    (Sides, 655_350, "brushsides"),
    (Entities, 65_536, ""),
    (Models, 4_096, "models"),
    (Land, 16_384, "dispinfos"),
    (Placements, 16_384, "texinfos"),
    (Textures, 8_192, "texdata"),
    (Overlays, 8_192, "overlays"),
    (StaticProps, 16_384, "static prop count"),
    (Switched, 96, ""),
    (Areas, 1_024, "areas"),
    (Cubemaps, 1_024, "cubemapsamples"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Count {
    pub what: What,
    pub used: usize,
    pub most: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    /// Small brushes that touch each other, such as a fountain.
    Thing,
    Texture,
    /// A kind of entity.
    Class,
}

/// Some of the map, and how much of the room it takes.
#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub by: By,
    /// Its main texture, or the kind of entity.
    pub name: String,
    pub count: usize,
    pub corners: usize,
    pub faces: usize,
    /// Entities that are there while you play.
    pub live: usize,
    pub keys: Vec<u32>,
    /// It can become a prop.
    pub prop: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Room {
    /// Only what can be known before a build.
    pub counts: Vec<Count>,
    /// The largest of each kind first.
    pub groups: Vec<Group>,
    /// Small brushes of the world that could be detail. Those that touch are together.
    pub small: Vec<Vec<u32>>,
    /// Props that act like moving ones, but nothing in the map moves them.
    pub idle: Vec<u32>,
}

/// How many groups of each kind are worth a line.
const LINES: usize = 40;
/// A brush of the world larger than this is more likely a wall.
const SMALL: f64 = 128.0;
/// The same for a brush that is detail already.
const SMALL_DETAIL: f64 = 512.0;
/// A brush no thicker than this is a bar or a post, however long it is.
const THIN: f64 = 16.0;
/// More brushes than this take too long to turn into props. Large things become several.
const MOST_IN_PROPS: usize = 1000;

type Spot = [i64; 3];

struct Solid {
    key: u32,
    /// Which entity it belongs to.
    owner: Option<usize>,
    low: Vec3,
    high: Vec3,
    corners: Vec<Spot>,
    faces: usize,
    main: String,
    /// Something only the compiler uses, such as a clip.
    tool: bool,
    land: usize,
}

struct Entity {
    key: u32,
    class: String,
    named: bool,
    /// Something could move it or change it.
    used: bool,
    brushes: bool,
}

fn is_tool(material: &str) -> bool {
    material.starts_with("tools/") && !material.starts_with("tools/toolsblack")
}

/// Sides with these leave nothing behind at all.
fn is_gone(material: &str) -> bool {
    ["toolshint", "toolsskip", "toolsorigin"]
        .iter()
        .any(|t| material.strip_prefix("tools/") == Some(t))
}

/// Kinds that only the compilers read, or that the game keeps without telling the players.
fn is_live(e: &Entity) -> bool {
    const NEVER: [&str; 16] = [
        "func_detail",
        "func_viscluster",
        "func_ladder",
        "prop_static",
        "prop_detail",
        "prop_detail_sprite",
        "info_overlay",
        "info_overlay_transition",
        "info_lighting",
        "info_no_dynamic_shadow",
        "info_null",
        "env_cubemap",
        "math_counter",
        "func_instance",
        // The game takes these away again once it has read them.
        "info_node",
        "info_node_air",
    ];
    let c = e.class.as_str();
    let lamp = c == "light" || c.starts_with("light_");
    !(NEVER.contains(&c)
        || c.starts_with("logic_")
        || c.starts_with("filter_")
        || c == "infodecal" && !e.named
        || lamp && !e.named && c != "light_dynamic")
}

/// Entities whose brushes don't become a model of their own.
fn is_melted(class: &str) -> bool {
    matches!(
        class,
        "func_detail" | "func_viscluster" | "func_ladder" | "func_areaportal"
    )
}

#[derive(Default)]
struct Reader {
    solids: Vec<Solid>,
    entities: Vec<Entity>,
    planes: HashSet<[i64; 4]>,
    placements: HashSet<String>,
    textures: HashSet<String>,
    sides: usize,
    lights: HashSet<String>,
}

impl Reader {
    fn solid(&mut self, s: &Block, owner: Option<usize>) {
        let all = brush::sides(s);
        let mut corners = HashSet::new();
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        let (mut faces, mut tool) = (0, false);
        let mut names: Vec<(&str, f64)> = Vec::new();
        let is_land = |b: &Block| b.blocks("dispinfo").next().is_some();
        let land = all.iter().filter(|(b, _)| is_land(b)).count();
        self.sides += all.len();
        for (block, side) in &all {
            if let Some((n, d)) = brush::plane(block) {
                // The compiler keeps each one from both sides.
                let turn = n.iter().find(|v| v.abs() > 1e-6).is_some_and(|v| *v < 0.0);
                let sign = if turn { -1.0 } else { 1.0 };
                let r = |v: f64, by: f64| (v * sign * by).round() as i64;
                self.planes
                    .insert([r(n[0], 1e4), r(n[1], 1e4), r(n[2], 1e4), r(d, 32.0)]);
            }
            for p in &side.corners {
                (0..3).for_each(|i| {
                    low[i] = low[i].min(p[i]);
                    high[i] = high[i].max(p[i]);
                });
            }
            tool |= is_tool(&side.material) && side.material != "tools/toolsnodraw";
            // When one side is terrain the game leaves out the other sides.
            if is_gone(&side.material) || side.corners.len() < 3 || (land > 0 && !is_land(block)) {
                continue;
            }
            corners.extend(
                side.corners
                    .iter()
                    .map(|p| p.map(|n| (n * 8.0).round() as i64)),
            );
            if is_tool(&side.material) && side.material != "tools/toolsskybox" {
                continue;
            }
            faces += 1;
            let get = |k: &str| block.get(k).unwrap_or_default();
            self.placements.insert(format!(
                "{} {} {} {}",
                side.material,
                get("uaxis"),
                get("vaxis"),
                get("lightmapscale")
            ));
            if !self.textures.contains(&side.material) {
                self.textures.insert(side.material.clone());
            }
            let size = area(&side.corners);
            match names.iter_mut().find(|n| n.0 == side.material) {
                Some(n) => n.1 += size,
                None => names.push((&side.material, size)),
            }
        }
        if low[0] > high[0] {
            return;
        }
        let main = names.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        self.solids.push(Solid {
            key: s.key(),
            owner,
            low,
            high,
            corners: corners.into_iter().collect(),
            faces,
            main: main.map_or(String::new(), |n| n.0.to_string()),
            tool,
            land,
        });
    }

    fn entity(&mut self, e: &Block) {
        let get = |k: &str| e.get(k).unwrap_or_default();
        let class = get("classname").to_lowercase();
        let name = get("targetname").to_lowercase();
        if class.starts_with("light") && !name.is_empty() {
            self.lights.insert(name.clone());
        }
        let index = self.entities.len();
        let brushes = e.blocks("solid").next().is_some();
        self.entities.push(Entity {
            key: e.key(),
            named: !name.is_empty(),
            used: !name.is_empty()
                || !get("parentname").is_empty()
                || !get("defaultanim").is_empty()
                || e.blocks("connections").next().is_some(),
            brushes,
            class,
        });
        for s in e.blocks("solid") {
            self.solid(s, Some(index));
        }
    }
}

fn area(corners: &[Vec3]) -> f64 {
    let sum = (2..corners.len()).fold([0.0; 3], |sum, i| {
        let wide = cross(sub(corners[i - 1], corners[0]), sub(corners[i], corners[0]));
        add(sum, wide)
    });
    dot(sum, sum).sqrt() / 2.0
}

/// The most the game allows.
pub fn most(what: What) -> usize {
    let found = MOST.iter().find(|m| m.0 == what);
    found.map_or(usize::MAX, |m| m.1)
}

/// Every brush that is detail. The world stays closed without them.
pub fn detail(map: &Document) -> HashSet<u32> {
    let all = map.blocks("entity").filter(|e| {
        let class = e.get("classname");
        class.is_some_and(|c| c.eq_ignore_ascii_case("func_detail"))
    });
    let brushes = all.flat_map(|e| e.blocks("solid").map(Block::key).collect::<Vec<_>>());
    brushes.collect()
}

/// Shapes of detail that touch and can become props, those with the most corners first. Those
/// with fewer than `worth` corners are left out.
pub fn pieces(map: &Document, worth: usize) -> Vec<Piece> {
    let map = &map.as_built();
    let mut r = Reader::default();
    for e in map.blocks("entity") {
        r.entity(e);
    }
    let detail = detail(map);
    let size = |s: &Solid| (0..3).map(|i| s.high[i] - s.low[i]).fold(0.0, f64::max);
    let all: Vec<&Solid> = r
        .solids
        .iter()
        .filter(|s| {
            let fits = !s.tool && s.land == 0 && s.faces > 0 && size(s) <= SMALL_DETAIL;
            fits && detail.contains(&s.key)
        })
        .collect();
    let mut all: Vec<Group> = things(&all);
    all.retain(|g| g.prop && g.corners >= worth);
    let first = |g: &Group| g.keys.iter().min().copied();
    all.sort_by(|a, b| b.corners.cmp(&a.corners).then(first(a).cmp(&first(b))));
    let piece = |g: Group| Piece {
        name: g.name,
        count: g.count,
        corners: g.corners,
        keys: g.keys,
    };
    all.into_iter().map(piece).collect()
}

/// Counts what is in a map that was not built yet. Things that stay out of the game are left out.
pub fn look(map: &Document) -> Room {
    let map = &map.as_built();
    let mut r = Reader::default();
    for world in map.blocks("world") {
        for s in world.blocks("solid") {
            r.solid(s, None);
        }
    }
    for e in map.blocks("entity") {
        r.entity(e);
    }
    let class = |c: &str| r.entities.iter().filter(|e| e.class == c).count();
    let all: HashSet<&Spot> = r.solids.iter().flat_map(|s| &s.corners).collect();
    let models = r
        .entities
        .iter()
        .filter(|e| e.brushes && !is_melted(&e.class));
    let used = |what: What| {
        Some(match what {
            Corners => all.len(),
            Faces => r.solids.iter().map(|s| s.faces).sum(),
            Planes => r.planes.len() * 2,
            Live => r.entities.iter().filter(|e| is_live(e)).count(),
            Brushes => r.solids.iter().filter(|s| s.land == 0).count(),
            Sides => r.sides,
            Entities => r.entities.len() + 1,
            Models => models.clone().count() + 1,
            Land => r.solids.iter().map(|s| s.land).sum(),
            Placements => r.placements.len(),
            Textures => r.textures.len(),
            Overlays => class("info_overlay"),
            StaticProps => class("prop_static"),
            Switched => r.lights.len(),
            Cubemaps => class("env_cubemap"),
            // Nobody knows these before the map is cut up.
            Joins | Portals | Areas => return None,
        })
    };
    let counts = MOST
        .iter()
        .filter_map(|(what, most, _)| {
            Some(Count {
                what: *what,
                used: used(*what)?,
                most: *most,
            })
        })
        .collect();
    let detail = |s: &Solid| {
        s.owner
            .is_some_and(|o| r.entities[o].class == "func_detail")
    };
    let size = |s: &Solid| (0..3).map(|i| s.high[i] - s.low[i]).fold(0.0, f64::max);
    let thin = |s: &Solid| (0..3).filter(|i| s.high[*i] - s.low[*i] <= THIN).count() > 1;
    let shown = |s: &Solid| !s.tool && s.land == 0 && s.faces > 0;
    let small: Vec<&Solid> = r
        .solids
        .iter()
        .filter(|s| s.owner.is_none() && shown(s) && (thin(s) || size(s) <= SMALL))
        .collect();
    let mut small: Vec<Vec<u32>> = things(&small).into_iter().map(|g| g.keys).collect();
    small.sort();
    let pieces: Vec<&Solid> = r
        .solids
        .iter()
        .filter(|s| {
            let most = if detail(s) { SMALL_DETAIL } else { SMALL };
            shown(s) && (detail(s) || s.owner.is_none()) && (thin(s) || size(s) <= most)
        })
        .collect();
    let mut groups = largest(things(&pieces));
    let mut textures: HashMap<&str, Vec<&Solid>> = HashMap::new();
    for s in r.solids.iter().filter(|s| shown(s)) {
        textures.entry(&s.main).or_default().push(s);
    }
    groups.extend(largest(
        textures.into_values().map(|l| group(By::Texture, &l)),
    ));
    let mut classes: HashMap<&str, Vec<&Entity>> = HashMap::new();
    for e in &r.entities {
        classes.entry(&e.class).or_default().push(e);
    }
    let mut classes: Vec<Group> = classes
        .into_iter()
        .map(|(name, list)| Group {
            by: By::Class,
            name: name.into(),
            count: list.len(),
            corners: 0,
            faces: 0,
            live: list.iter().filter(|e| is_live(e)).count(),
            keys: list.iter().map(|e| e.key).collect(),
            prop: false,
        })
        .collect();
    classes.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
    groups.extend(classes);
    let idle = r
        .entities
        .iter()
        .filter(|e| e.class.starts_with("prop_dynamic") && !e.used);
    Room {
        counts,
        groups,
        small,
        idle: idle.map(|e| e.key).collect(),
    }
}

fn group(by: By, list: &[&Solid]) -> Group {
    let mut names: HashMap<&str, usize> = HashMap::new();
    for s in list {
        *names.entry(&s.main).or_default() += s.corners.len();
    }
    // The same map must give the same name each time.
    let name = names.into_iter().max_by_key(|(n, c)| (*c, *n));
    let corners: HashSet<&Spot> = list.iter().flat_map(|s| &s.corners).collect();
    Group {
        by,
        name: name.unwrap_or_default().0.into(),
        count: list.len(),
        corners: corners.len(),
        faces: list.iter().map(|s| s.faces).sum(),
        live: 0,
        keys: list.iter().map(|s| s.key).collect(),
        prop: by == By::Thing && list.len() <= MOST_IN_PROPS,
    }
}

fn largest(all: impl IntoIterator<Item = Group>) -> Vec<Group> {
    let mut all: Vec<Group> = all.into_iter().collect();
    all.sort_by(|a, b| {
        let first = |g: &Group| g.keys.iter().min().copied();
        b.corners.cmp(&a.corners).then(first(a).cmp(&first(b)))
    });
    all.truncate(LINES);
    all
}

/// Brushes that touch, together. Those that look the same may also stand next to each other, such
/// as the posts of a railing.
fn things(pieces: &[&Solid]) -> Vec<Group> {
    const CELL: f64 = 128.0;
    const NEAR: f64 = 1.0;
    const NEXT: f64 = 16.0;
    let mut boss: Vec<usize> = (0..pieces.len()).collect();
    fn top(boss: &mut [usize], mut i: usize) -> usize {
        while boss[i] != i {
            boss[i] = boss[boss[i]];
            i = boss[i];
        }
        i
    }
    let mut cells: HashMap<Spot, Vec<usize>> = HashMap::new();
    for (i, s) in pieces.iter().enumerate() {
        let from = s.low.map(|n| ((n - NEXT) / CELL).floor() as i64);
        let to = s.high.map(|n| ((n + NEXT) / CELL).floor() as i64);
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                for z in from[2]..=to[2] {
                    let here = cells.entry([x, y, z]).or_default();
                    for j in here.iter() {
                        let o = pieces[*j];
                        let gap = if s.main == o.main { NEXT } else { NEAR };
                        let touch = (0..3)
                            .all(|n| s.low[n] <= o.high[n] + gap && o.low[n] <= s.high[n] + gap);
                        if touch {
                            let (a, b) = (top(&mut boss, i), top(&mut boss, *j));
                            boss[a.max(b)] = a.min(b);
                        }
                    }
                    here.push(i);
                }
            }
        }
    }
    let mut sets: HashMap<usize, Vec<&Solid>> = HashMap::new();
    for (i, s) in pieces.iter().enumerate() {
        sets.entry(top(&mut boss, i)).or_default().push(s);
    }
    sets.into_values().map(|l| group(By::Thing, &l)).collect()
}

/// Reads what `vbspinfo` writes.
pub fn read(text: &str) -> Vec<Count> {
    let mut out = Vec::new();
    for line in text.lines() {
        // The name, then used/most, then the same in bytes.
        let Some((left, _)) = line.split_once('/') else {
            continue;
        };
        let left = left.trim();
        let Some((name, used)) = left.rsplit_once(char::is_whitespace) else {
            continue;
        };
        let found = MOST
            .iter()
            .find(|(_, _, n)| !n.is_empty() && *n == name.trim());
        if let (Some((what, most, _)), Ok(used)) = (found, used.parse()) {
            let said = line.split('/').nth(1).unwrap_or_default();
            let said = said.split_whitespace().next().unwrap_or_default();
            // Some have no most of their own there.
            let said = said.parse().ok().filter(|n| *n > 0);
            out.push(Count {
                what: *what,
                used,
                most: said.unwrap_or(*most),
            });
        }
    }
    out
}

/// What is really in a map that was just cut up, in `folder`. Empty when the game can't tell.
pub fn counted(gmod: &Path, folder: &Path, name: &str) -> Vec<Count> {
    let mut out = info(gmod, folder, name)
        .map(|t| read(&t))
        .unwrap_or_default();
    let portals = fs::read_to_string(folder.join(format!("{name}.prt"))).ok();
    if let Some(n) = portals.and_then(|t| t.lines().nth(2)?.trim().parse().ok()) {
        out.push(Count {
            what: Portals,
            used: n,
            most: 32_768,
        });
    }
    out
}

fn info(gmod: &Path, folder: &Path, name: &str) -> Option<String> {
    let exe = gmod.join("bin/vbspinfo.exe");
    let said = folder.join(format!("{name}.info.txt"));
    let mut c = Command::new(exe);
    // It can't open a map with a folder in its name when that folder is not under this one.
    c.current_dir(folder)
        .arg(format!("{name}.bsp"))
        .stdin(Stdio::null())
        .stdout(fs::File::create(&said).ok()?)
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(NO_WINDOW);
    }
    let mut child = c.spawn().ok()?;
    let start = Instant::now();
    // It only reads the file. When it hangs, a build must not hang with it.
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let data = fs::read(said).ok()?;
    Some(String::from_utf8_lossy(&data).into_owned())
}
