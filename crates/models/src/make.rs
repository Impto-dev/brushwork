//! Turns a shape into a model the game can use, with the game's own model compiler.

use crate::blender::{quiet, wait};
use crate::mesh::*;
use crate::split::{split, whole, Hull, Limits, Part};
use crate::texture;
use content::Content;
use edit::NewSide;
use scene::brush::Axis;
use scene::math::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Use {
    #[default]
    Prop,
    /// Blocks in the map, that can be changed there.
    Blocks,
    /// A ladder.
    Climb,
    /// Can't be seen, only bumped into.
    Bump,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bump {
    /// Follows the shape.
    #[default]
    Shape,
    /// One simple shape around it.
    Simple,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Map units for one metre in the file.
    pub unit: f64,
    /// The file has Z up, although its kind normally has Y up.
    pub upright: bool,
    pub bump: Bump,
    /// What it sounds like when you walk on it or hit it.
    pub sound: String,
    /// What each object becomes. Those that are not here are props.
    pub uses: BTreeMap<String, Use>,
    /// Textures of the game to use instead of those in the file.
    pub swaps: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            unit: 39.37,
            upright: false,
            bump: Bump::Shape,
            sound: "default".into(),
            uses: BTreeMap::new(),
            swaps: BTreeMap::new(),
        }
    }
}

/// Things people know the sound of. All are in the game's `surfaceproperties.txt`.
pub const SOUNDS: [&str; 12] = [
    "default", "wood", "metal", "concrete", "brick", "glass", "plastic", "tile", "dirt", "grass",
    "rubber", "carpet",
];

/// Sides with this are not shown.
pub const NOTHING: &str = "tools/toolsnodraw";

/// The game keeps corners in 16 bits.
const MOST: usize = 60_000;
/// Parts to bump into. The game gets slow with more.
const MOST_BUMPS: usize = 96;
/// Blocks from one object.
const MOST_BLOCKS: usize = 128;

/// A ladder: where its foot and its top are, and which way its front looks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ladder {
    pub foot: Vec3,
    pub top: Vec3,
    pub front: Vec3,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Made {
    /// What goes into the map as blocks.
    pub blocks: Vec<Vec<NewSide>>,
    pub ladders: Vec<Ladder>,
    /// Part of it is a prop.
    pub prop: bool,
    pub triangles: usize,
    pub bumps: usize,
    pub size: Vec3,
    pub notes: Vec<String>,
}

/// Names for files: small letters, numbers and lines.
pub fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out: String = out.trim_end_matches('_').chars().take(40).collect();
    if out.is_empty() {
        "model".into()
    } else {
        out
    }
}

/// The shape in map units, standing on `base`.
pub fn sized(shape: &Shape, s: &Settings, base: Vec3) -> Vec<(Use, Object)> {
    let turn = |[x, y, z]: Vec3| if s.upright { [x, z, -y] } else { [x, y, z] };
    let all = shape.objects.iter().map(|o| {
        let tris = o.tris.iter().map(|t| {
            let mut t = t.map(|p| mul(sub(turn(p), base), s.unit));
            t.normal = t.normal.map(turn);
            t
        });
        let used = s.uses.get(&o.name).copied().unwrap_or_default();
        (
            used,
            Object {
                name: o.name.clone(),
                tris: tris.collect(),
            },
        )
    });
    all.filter(|(u, _)| *u != Use::Leave).collect()
}

/// The middle of the bottom, in metres. It becomes the spot the model is placed by.
pub fn base(shape: &Shape, s: &Settings) -> Vec3 {
    let turned = Settings {
        unit: 1.0,
        ..s.clone()
    };
    let all = sized(shape, &turned, [0.0; 3]);
    let (low, high) =
        bounds(all.iter().flat_map(|(_, o)| &o.tris).flat_map(|t| t.at)).unwrap_or_default();
    [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, low[2]]
}

/// What the player bumps into.
pub fn bumps(all: &[(Use, Object)], how: Bump) -> Vec<Hull> {
    let solid = |u: &Use| matches!(u, Use::Prop | Use::Bump);
    let tris: Vec<Tri> = all
        .iter()
        .filter(|(u, _)| solid(u))
        .flat_map(|(_, o)| o.tris.clone())
        .collect();
    if tris.is_empty() || how == Bump::Nothing {
        return Vec::new();
    }
    if how == Bump::Simple {
        return Hull::around(tris.iter().flat_map(|t| t.at))
            .into_iter()
            .collect();
    }
    // Objects without dents stay as they are, even where they touch.
    let each = || all.iter().filter(|(u, _)| solid(u));
    if each().count() <= MOST_BUMPS {
        let plain: Option<Vec<Hull>> = each().map(|(_, o)| whole(&o.tris)).collect();
        if let Some(plain) = plain {
            return plain;
        }
    }
    let (low, high) = bounds(tris.iter().flat_map(|t| t.at)).unwrap_or_default();
    let long = (0..3).map(|i| high[i] - low[i]).fold(0.0, f64::max);
    let limits = Limits {
        // Nobody feels a dent of an inch, and on something large not a bit more either.
        dent: (long * 0.006).clamp(0.5, 4.0),
        parts: MOST_BUMPS,
        thick: 2.0,
    };
    split(&tris, &limits).into_iter().map(|p| p.hull).collect()
}

/// The blocks an object becomes.
pub fn blocks(o: &Object) -> Vec<Part> {
    let limits = Limits {
        dent: 0.2,
        parts: MOST_BLOCKS,
        thick: 4.0,
    };
    split(&o.tris, &limits)
}

fn sides(part: &Part, look: &dyn Fn(usize) -> (String, f64, f64)) -> Vec<NewSide> {
    let hull = &part.hull;
    let mut out = Vec::new();
    for (n, d) in &hull.flats {
        // The widest three corners describe a side best.
        let on: Vec<Vec3> = hull
            .points
            .iter()
            .copied()
            .filter(|p| (dot(*n, *p) - d).abs() < 0.03)
            .collect();
        let mut best = (0.0, None);
        for (i, a) in on.iter().enumerate() {
            for (j, b) in on.iter().enumerate().skip(i + 1) {
                for c in &on[j + 1..] {
                    let wide = cross(sub(*b, *a), sub(*c, *a));
                    let size = dot(wide, wide);
                    if size > best.0 {
                        // Clockwise seen from outside.
                        best = (
                            size,
                            Some(if dot(wide, *n) > 0.0 {
                                [*a, *c, *b]
                            } else {
                                [*a, *b, *c]
                            }),
                        );
                    }
                }
            }
        }
        let Some(points) = best.1 else {
            continue;
        };
        // The largest triangle that lies in this side says what it looks like.
        let lies = |t: &&Tri| {
            let flat = unit(t.cross()).is_some_and(|m| dot(m, *n) > 0.98);
            flat && t.at.iter().all(|p| (dot(*n, *p) - d).abs() < 0.3)
        };
        let size = |t: &Tri| dot(t.cross(), t.cross());
        let seen = part
            .tris
            .iter()
            .filter(lies)
            .max_by(|a, b| size(a).total_cmp(&size(b)));
        let mut side = NewSide {
            points,
            material: "tools/toolsnodraw".into(),
            axes: None,
        };
        if let Some(t) = seen {
            let (material, w, h) = look(t.paint);
            side.material = material;
            side.axes = axes(t, w, h);
        }
        out.push(side);
    }
    out
}

/// How the picture lies on a triangle, the way a map writes it.
fn axes(t: &Tri, w: f64, h: f64) -> Option<[Axis; 2]> {
    let [a, b, c] = t.at;
    let (e, f, wide) = (sub(b, a), sub(c, a), t.cross());
    let across = dot(wide, wide);
    let axis = |i: usize, size: f64| {
        let (p, q) = (t.uv[1][i] - t.uv[0][i], t.uv[2][i] - t.uv[0][i]);
        let slope = mul(
            add(mul(cross(f, wide), p), mul(cross(wide, e), q)),
            size / across,
        );
        let long = dot(slope, slope).sqrt();
        let dir = unit(slope).filter(|_| long > 1e-4)?;
        let shift = (t.uv[0][i] * size - dot(slope, a)).rem_euclid(size);
        Some(Axis {
            dir,
            shift,
            scale: 1.0 / long,
        })
    };
    let (u, v) = (axis(0, w)?, axis(1, h)?);
    // Without two directions there is no picture, only a smear.
    (dot(u.dir, v.dir).abs() < 0.99).then_some([u, v])
}

fn ladder(o: &Object, others: Option<Vec3>) -> Option<Ladder> {
    let (low, high) = bounds(o.tris.iter().flat_map(|t| t.at))?;
    let middle = mul(add(low, high), 0.5);
    let thin = usize::from(high[1] - low[1] < high[0] - low[0]);
    // It leans against the rest, so its front looks away from that.
    let away = others.map_or(-1.0, |p| middle[thin] - p[thin]);
    let sign = if away >= 0.0 { 1.0 } else { -1.0 };
    let mut front = [0.0; 3];
    front[thin] = sign;
    // A player is 32 wide and must fit in front of it.
    let out = (high[thin] - low[thin]) / 2.0 + 18.0;
    let spot = |z: f64| {
        let mut p = add(middle, mul(front, out));
        p[2] = z;
        p
    };
    Some(Ladder {
        foot: spot(low[2] + 1.0),
        top: spot(high[2]),
        front,
    })
}

/// Everything the compiler needs, and where the results go.
pub struct Job<'a> {
    pub gmod: &'a Path,
    pub content: &'a Content,
    /// Emptied first.
    pub work: &'a Path,
    /// Such as `brushwork/k3f9x2`.
    pub folder: &'a str,
    pub name: &'a str,
    pub stop: &'a AtomicBool,
}

/// Makes the model in `work/game`, in the same folders as in the game.
pub fn make(shape: &Shape, s: &Settings, base: Vec3, job: &Job) -> Result<Made, String> {
    let write = |e: std::io::Error| format!("The model could not be made. {e}");
    if job.work.exists() {
        fs::remove_dir_all(job.work).map_err(write)?;
    }
    let game = job.work.join("game");
    fs::create_dir_all(&game).map_err(write)?;
    if !(1e-3..=1e5).contains(&s.unit) {
        return Err("That size can't be used.".into());
    }
    let all = sized(shape, s, base);
    let every = || all.iter().flat_map(|(_, o)| &o.tris);
    let (low, high) = bounds(every().flat_map(|t| t.at))
        .ok_or("There is nothing in this file that can be seen.")?;
    let size = sub(high, low);
    if size.iter().any(|n| *n > 16000.0) {
        return Err("It is bigger than a whole map. Make it smaller.".into());
    }
    if size.iter().all(|n| *n < 0.5) {
        return Err("It is too small to see. Make it bigger.".into());
    }
    let mut made = Made {
        size,
        triangles: every().count(),
        notes: shape.notes.clone(),
        ..Made::default()
    };

    let used: BTreeSet<usize> = every().map(|t| t.paint).collect();
    let looks = materials(shape, s, &used, job, &game, &mut made.notes)?;

    // Blocks
    let block_look = |i: usize| {
        let l = &looks[&i];
        (l.block.clone(), l.size[0], l.size[1])
    };
    for (_, o) in all.iter().filter(|(u, _)| *u == Use::Blocks) {
        let parts = blocks(o);
        if parts.len() >= MOST_BLOCKS || parts.iter().any(|p| p.dent > 2.0) {
            made.notes.push(format!("{} has too much detail for blocks, so they are only close to its shape. As a prop it looks right.", o.name));
        }
        let new = parts.iter().map(|p| sides(p, &block_look));
        made.blocks.extend(new.filter(|b| b.len() > 3));
    }

    // Ladders
    for (i, (_, o)) in all
        .iter()
        .enumerate()
        .filter(|(_, (u, _))| *u == Use::Climb)
    {
        let others = all.iter().enumerate().filter(|(j, _)| *j != i);
        let around = bounds(others.flat_map(|(_, (_, o))| &o.tris).flat_map(|t| t.at));
        made.ladders.extend(ladder(
            o,
            around.map(|(low, high)| mul(add(low, high), 0.5)),
        ));
    }

    // Props. The one with everything is also what you see before it is placed.
    let seen = |u: Use| u == Use::Prop || u == Use::Climb;
    let prop: Vec<&Tri> = all
        .iter()
        .filter(|(u, _)| seen(*u))
        .flat_map(|(_, o)| &o.tris)
        .collect();
    let with_blocks: Vec<&Tri> = all
        .iter()
        .filter(|(u, _)| seen(*u) || *u == Use::Blocks)
        .flat_map(|(_, o)| &o.tris)
        .collect();
    let bump = bumps(&all, s.bump);
    made.bumps = bump.len();
    made.prop = !prop.is_empty() || !bump.is_empty();
    if !made.blocks.is_empty() && made.prop {
        compile(
            &prop,
            &bump,
            &looks,
            s,
            &format!("{}_prop", job.name),
            job,
            &game,
        )?;
    }
    compile(&with_blocks, &bump, &looks, s, job.name, job, &game)?;
    Ok(made)
}

struct Look {
    /// The name in the model, without its folder.
    model: String,
    /// The material for blocks.
    block: String,
    size: [f64; 2],
}

fn materials(
    shape: &Shape,
    s: &Settings,
    used: &BTreeSet<usize>,
    job: &Job,
    game: &Path,
    notes: &mut Vec<String>,
) -> Result<HashMap<usize, Look>, String> {
    let write = |e: std::io::Error| format!("The model could not be made. {e}");
    let own = format!("{}/{}", job.folder, job.name);
    let put = |path: String, data: &[u8]| {
        let to = game.join("materials").join(path);
        fs::create_dir_all(to.parent().unwrap_or(game))
            .and_then(|()| fs::write(to, data))
            .map_err(write)
    };
    let mut names = BTreeSet::new();
    let mut out = HashMap::new();
    for i in used {
        let paint = shape
            .paints
            .get(*i)
            .cloned()
            .unwrap_or_else(|| Paint::plain("plain"));
        let mut name = plain(&paint.name);
        while !names.insert(name.clone()) {
            name.push('x');
        }
        let mut more = String::new();
        match paint.see {
            See::Holes => more += "\t\"$alphatest\" \"1\"\n",
            See::Through => more += "\t\"$translucent\" \"1\"\n",
            See::Solid => {}
        }
        if paint.two_sided {
            more += "\t\"$nocull\" \"1\"\n";
        }
        let sound = if SOUNDS.contains(&s.sound.as_str()) {
            &s.sound
        } else {
            "default"
        };
        let vmt = |path: String, shader: &str, texture: &str, more: &str| {
            let text = format!("\"{shader}\"\n{{\n\t\"$basetexture\" \"{texture}\"\n\t\"$surfaceprop\" \"{sound}\"\n{more}}}\n");
            put(path, text.as_bytes())
        };
        let swap = s.swaps.get(&paint.name).filter(|m| !m.is_empty());
        let swap = swap.and_then(|m| {
            let found = content::look::picture(job.content, m, 4096)?;
            let look = content::vmt::Material::load(job.content, m)?;
            let texture = look
                .get("$basetexture")?
                .trim()
                .trim_end_matches(".vtf")
                .to_string();
            // Glass and fences stay the way they are.
            let keep = ["$alphatest", "$translucent", "$nocull", "$additive"];
            let keep: String = keep
                .iter()
                .filter(|k| look.on(k))
                .map(|k| format!("\t\"{k}\" \"1\"\n"))
                .collect();
            Some((
                m.clone(),
                texture,
                keep,
                [found.width as f64, found.height as f64],
            ))
        });
        let gone = s.swaps.get(&paint.name).is_some_and(|m| m == NOTHING);
        let look = if gone {
            vmt(
                format!("models/{own}/{name}.vmt"),
                "VertexLitGeneric",
                NOTHING,
                "\t\"$model\" \"1\"\n\t\"$no_draw\" \"1\"\n",
            )?;
            Look {
                model: name,
                block: NOTHING.into(),
                size: [64.0; 2],
            }
        } else if let Some((material, texture, keep, size)) = swap {
            vmt(
                format!("models/{own}/{name}.vmt"),
                "VertexLitGeneric",
                &texture,
                &format!("\t\"$model\" \"1\"\n{keep}"),
            )?;
            Look {
                model: name,
                block: material,
                size,
            }
        } else {
            let picture = texture::picture(&paint).unwrap_or_else(|| {
                notes.push(format!(
                    "The picture of {} can't be read, so it is one colour.",
                    paint.name
                ));
                let plain = Paint {
                    picture: None,
                    ..paint.clone()
                };
                texture::picture(&plain).expect("a plain colour always works")
            });
            let texture = format!("models/{own}/{name}");
            put(format!("{texture}.vtf"), &texture::vtf(&picture))?;
            vmt(
                format!("{texture}.vmt"),
                "VertexLitGeneric",
                &texture,
                &format!("\t\"$model\" \"1\"\n{more}"),
            )?;
            vmt(
                format!("{own}/{name}.vmt"),
                "LightmappedGeneric",
                &texture,
                &more,
            )?;
            Look {
                model: name.clone(),
                block: format!("{own}/{name}"),
                size: [picture.width().into(), picture.height().into()],
            }
        };
        out.insert(*i, look);
    }
    Ok(out)
}

const HEAD: &str =
    "version 1\nnodes\n0 \"root\" -1\nend\nskeleton\ntime 0\n0 0 0 0 0 0 0\nend\ntriangles\n";

/// The compiler turns models a quarter, so they go in turned back.
fn turned([x, y, z]: Vec3) -> Vec3 {
    [y, -x, z]
}

fn corner(out: &mut String, p: Vec3, n: Vec3, uv: [f64; 2]) {
    let (p, n) = (turned(p), turned(n));
    let _ = writeln!(
        out,
        "0 {:.5} {:.5} {:.5} {:.5} {:.5} {:.5} {:.6} {:.6}",
        p[0],
        p[1],
        p[2],
        n[0],
        n[1],
        n[2],
        uv[0],
        1.0 - uv[1]
    );
}

fn compile(
    tris: &[&Tri],
    bump: &[Hull],
    looks: &HashMap<usize, Look>,
    s: &Settings,
    name: &str,
    job: &Job,
    game: &Path,
) -> Result<(), String> {
    let write = |e: std::io::Error| format!("The model could not be made. {e}");
    let mut text = HEAD.to_string();
    let mut corners = BTreeSet::new();
    for t in tris {
        let _ = writeln!(text, "{}", looks[&t.paint].model);
        for i in 0..3 {
            let bits = |v: f64| (v * 1000.0) as i64;
            corners.insert((
                t.at[i].map(bits),
                t.normal[i].map(bits),
                t.uv[i].map(bits),
                t.paint,
            ));
            corner(&mut text, t.at[i], t.normal[i], t.uv[i]);
        }
    }
    if corners.len() > MOST {
        return Err(format!(
            "This model has too much detail for the game: {} corners, and {MOST} is the most. In Blender, the Decimate modifier makes it lighter.",
            corners.len()
        ));
    }
    if tris.is_empty() {
        // Nothing to see, but the compiler wants something.
        let _ = writeln!(
            text,
            "{}",
            looks.values().next().map_or("none", |l| &l.model)
        );
        for p in [[0.0; 3], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]] {
            corner(&mut text, p, [0.0, 0.0, 1.0], [0.0; 2]);
        }
    }
    text += "end\n";
    fs::write(job.work.join("looks.smd"), text).map_err(write)?;
    let mut qc = format!(
        "$modelname \"{}/{name}.mdl\"\n$staticprop\n$surfaceprop \"{}\"\n$cdmaterials \"models/{}/{}/\"\n$body body \"looks.smd\"\n$sequence idle \"looks.smd\"\n",
        job.folder,
        if SOUNDS.contains(&s.sound.as_str()) { &s.sound } else { "default" },
        job.folder,
        job.name,
    );
    if !bump.is_empty() {
        let mut text = HEAD.to_string();
        for h in bump {
            // Corners that share a direction hang together, and each part must hang together.
            let middle = mul(
                h.points.iter().fold([0.0; 3], |a, p| add(a, *p)),
                1.0 / h.points.len() as f64,
            );
            for side in &h.sides {
                text += "bump\n";
                for i in side {
                    let p = h.points[*i];
                    corner(
                        &mut text,
                        p,
                        unit(sub(p, middle)).unwrap_or([0.0, 0.0, 1.0]),
                        [0.0; 2],
                    );
                }
            }
        }
        text += "end\n";
        fs::write(job.work.join("bump.smd"), text).map_err(write)?;
        let _ = write!(qc, "$collisionmodel \"bump.smd\"\n{{\n\t$mass 100\n\t$concave\n\t$maxconvexpieces {}\n}}\n", bump.len() + 8);
    }
    fs::write(job.work.join("model.qc"), qc).map_err(write)?;
    fs::copy(
        job.gmod.join("garrysmod/gameinfo.txt"),
        game.join("gameinfo.txt"),
    )
    .map_err(write)?;
    let tool = ["bin/win64/studiomdl.exe", "bin/studiomdl.exe"].map(|p| job.gmod.join(p));
    let tool = tool
        .iter()
        .find(|t| t.is_file())
        .ok_or("studiomdl.exe is missing from Garry's Mod. In Steam, verify the game's files.")?;
    let mut c = quiet(tool);
    c.current_dir(job.work)
        .arg("-game")
        .arg(game)
        .args(["-nop4", "-nox360", "model.qc"]);
    let said = wait(
        c,
        &job.work.join("said.txt"),
        Duration::from_secs(180),
        job.stop,
    )?;
    if game
        .join(format!("models/{}/{name}.mdl", job.folder))
        .is_file()
    {
        return Ok(());
    }
    let why = said
        .lines()
        .rev()
        .find(|l| l.to_uppercase().contains("ERROR"))
        .unwrap_or_default()
        .trim();
    Err(format!("Garry's Mod's model compiler stopped. {why}"))
}
