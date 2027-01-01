//! Every change the editor can make to a map.
//!
//! Buttons, and later scripts and the AI helper, all go through [`apply`]. It never touches the
//! map it is given: it returns a changed copy, or a reason why not. Every brush it changed has been
//! checked, so a brush the game cannot use never gets into the map.

mod ground;
mod groups;
mod land;
mod shape;
mod turn;

use scene::brush::{sides, Axis};
use scene::math::*;
use serde::{Deserialize, Serialize};
use shape::*;
use std::collections::HashSet;
use vmf::{Block, Document, Node};

pub use ground::{Form, Land, Shades};
pub use groups::{groups, Group};
pub use land::{How, Path, Stroke, DAB};
pub use shape::check;
pub use turn::placed;

/// One side of one brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FaceId {
    pub key: u32,
    pub side: usize,
}

/// Moves or turns one thing. `class` also makes it another kind of entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub key: u32,
    pub matrix: [f64; 12],
    #[serde(default)]
    pub class: Option<String>,
}

/// One side of a new brush.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewSide {
    /// Clockwise seen from outside.
    pub points: [Vec3; 3],
    pub material: String,
    /// How the texture lies. Without this it lies along the map.
    pub axes: Option<[Axis; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewEntity {
    pub class: String,
    pub origin: Vec3,
    pub values: Vec<(String, String)>,
}

/// What one entity sets off, and what it is called.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Links {
    pub key: u32,
    /// Everything it sets off, as the map file has it. Left out it stays as it is.
    #[serde(default)]
    pub outputs: Option<Vec<(String, String)>>,
    /// Others can only reach it by a name.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    /// A new square block.
    AddBlock {
        low: Vec3,
        high: Vec3,
        material: String,
    },
    AddEntity {
        class: String,
        origin: Vec3,
        values: Vec<(String, String)>,
    },
    /// Many at once, such as props from the brush.
    AddEntities {
        list: Vec<NewEntity>,
    },
    Delete {
        keys: Vec<u32>,
    },
    Duplicate {
        keys: Vec<u32>,
        by: Vec3,
    },
    /// Moves, turns or resizes. `matrix` is three rows of four: turn and size, then the move.
    Transform {
        keys: Vec<u32>,
        matrix: [f64; 12],
        texture_lock: bool,
    },
    /// Moves each thing its own way, such as props that fell.
    Each {
        list: Vec<Step>,
    },
    /// Moves one side in or out. The sides around it follow.
    PushFace {
        face: FaceId,
        by: f64,
    },
    /// Pulls a new brush out of a side.
    Extrude {
        face: FaceId,
        by: f64,
    },
    /// Draws a shape on a side. Pulled out it becomes a new brush, pushed in it becomes a hole.
    DrawOnFace {
        face: FaceId,
        corners: Vec<Vec3>,
        by: f64,
        material: String,
    },
    /// Cuts along a flat plane and keeps both parts.
    Cut {
        keys: Vec<u32>,
        point: Vec3,
        normal: Vec3,
    },
    /// Takes everything inside a box out of brushes, for doorways and windows.
    CutOut {
        keys: Vec<u32>,
        low: Vec3,
        high: Vec3,
    },
    /// Turns solid blocks into rooms with walls this thick.
    Hollow {
        keys: Vec<u32>,
        wall: f64,
    },
    /// A closed room. The size counts its walls, so two rooms can stand side by side.
    Room {
        low: Vec3,
        high: Vec3,
        wall: f64,
        material: String,
    },
    /// A doorway or window: goes through the wall, and through a second one right behind it.
    Opening {
        face: FaceId,
        corners: Vec<Vec3>,
    },
    /// Steps that fill a box, climbing towards `up`.
    Stairs {
        low: Vec3,
        high: Vec3,
        up: Way,
        material: String,
    },
    Ramp {
        low: Vec3,
        high: Vec3,
        up: Way,
        material: String,
    },
    /// The smallest block without dents that holds all these points. For wedges, arches and pillars.
    AddShape {
        points: Vec<Vec3>,
        material: String,
    },
    /// Many brushes, side by side, such as a model that became blocks.
    AddSolids {
        list: Vec<Vec<NewSide>>,
    },
    /// Swaps one material for another on brushes and brush entities.
    SwapMaterial {
        keys: Vec<u32>,
        from: String,
        to: String,
    },
    /// Puts a material on some sides and on every side of some brushes or entities.
    Paint {
        faces: Vec<FaceId>,
        keys: Vec<u32>,
        material: String,
    },
    /// Moves or resizes the texture on sides. Anything left out stays as it is.
    Texture {
        faces: Vec<FaceId>,
        shift: [Option<f64>; 2],
        scale: [Option<f64>; 2],
        turn: f64,
    },
    /// Stretches the texture to cover each side once. `size` is the texture's size in pixels.
    /// A size below zero mirrors it, and then `start` is the other edge.
    FitTexture {
        faces: Vec<FaceId>,
        size: [f64; 2],
        /// Pixels where the part to show starts, when `size` is only a part.
        #[serde(default)]
        start: [f64; 2],
        /// Lays the texture straight first.
        #[serde(default)]
        straight: bool,
    },
    /// Lays the texture straight again.
    AlignTexture {
        faces: Vec<FaceId>,
    },
    /// Changes values of entities. An empty value removes it.
    SetValues {
        keys: Vec<u32>,
        values: Vec<(String, String)>,
    },
    /// Changes what sets off what. Names go along, so a link and the name it needs are one step.
    Link {
        list: Vec<Links>,
    },
    /// Makes brushes into one entity, such as a door.
    Tie {
        keys: Vec<u32>,
        class: String,
    },
    /// Makes brushes into something that works, such as a button, with its settings and texture.
    Make {
        keys: Vec<u32>,
        class: String,
        values: Vec<(String, String)>,
        #[serde(default)]
        material: Option<String>,
    },
    /// Several changes as one step.
    All {
        list: Vec<Command>,
    },
    /// Turns brush entities back into plain world brushes.
    Untie {
        keys: Vec<u32>,
    },
    /// New land, such as hills or an island.
    AddLand(Land),
    /// A stroke of the terrain brush.
    Sculpt(Stroke),
    /// Paints whole pieces of terrain with their second texture. Without keys all ground in the map.
    PaintLand {
        keys: Vec<u32>,
        /// Where it is steep.
        steep: bool,
        /// Down in the low parts.
        low: bool,
    },
    /// Lays a path over terrain.
    Path(Path),
    /// Turns flat sides into terrain.
    Bend {
        faces: Vec<FaceId>,
    },
    /// Puts things out of sight, or brings them back.
    Hide {
        keys: Vec<u32>,
        hide: bool,
    },
    /// Whether hidden things stay out of the game.
    LeaveHidden {
        on: bool,
    },
    /// A new group, with these things in it. They stay in their other groups too.
    AddGroup {
        name: String,
        keys: Vec<u32>,
        #[serde(default)]
        parent: Option<u32>,
    },
    /// Puts things in a group and out of their others. `also` keeps the others. Without a group
    /// they are in none after it.
    PutInGroup {
        keys: Vec<u32>,
        group: Option<u32>,
        #[serde(default)]
        also: bool,
    },
    /// Another name or colour. The colour is red, green and blue, as in `255 128 0`.
    ChangeGroup {
        group: u32,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        color: Option<String>,
    },
    /// Puts a group inside another, or on its own.
    MoveGroup {
        group: u32,
        parent: Option<u32>,
    },
    /// The things in it stay in the map.
    RemoveGroup {
        group: u32,
    },
}

/// A direction along the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Way {
    /// 0 is X and 1 is Y.
    pub axis: usize,
    pub back: bool,
}

impl Command {
    /// For the undo list.
    pub fn name(&self) -> &'static str {
        match self {
            Command::AddBlock { .. } => "Add block",
            Command::AddEntity { .. } => "Add entity",
            Command::AddEntities { .. } => "Paint props",
            Command::Each { .. } => "Drop",
            Command::Delete { .. } => "Delete",
            Command::Duplicate { .. } => "Duplicate",
            Command::Transform { .. } => "Move",
            Command::PushFace { .. } => "Move face",
            Command::Extrude { .. } => "Extrude",
            Command::DrawOnFace { by, .. } if *by < 0.0 => "Cut a hole",
            Command::DrawOnFace { .. } => "Pull out a shape",
            Command::Cut { .. } => "Cut",
            Command::CutOut { .. } => "Cut a hole",
            Command::Hollow { .. } | Command::Room { .. } => "Make a room",
            Command::Opening { .. } => "Make an opening",
            Command::Stairs { .. } => "Add stairs",
            Command::Ramp { .. } => "Add ramp",
            Command::AddShape { .. } => "Add shape",
            Command::AddSolids { .. } => "Add blocks",
            Command::Paint { .. } | Command::SwapMaterial { .. } => "Set material",
            Command::Texture { .. } | Command::FitTexture { .. } | Command::AlignTexture { .. } => {
                "Change texture"
            }
            Command::SetValues { .. } => "Change settings",
            Command::Link { .. } => "Change links",
            Command::Tie { .. } | Command::Make { .. } => "Make entity",
            // The last one is what it was all for.
            Command::All { list } => list.last().map_or("Nothing", Command::name),
            Command::Untie { .. } => "Turn into brushes",
            Command::AddLand(_) => "Make land",
            Command::Sculpt(s) if matches!(s.how, How::First | How::Second) => "Paint terrain",
            Command::Sculpt(_) => "Shape terrain",
            Command::PaintLand { .. } => "Paint terrain",
            Command::Path(_) => "Make a path",
            Command::Bend { .. } => "Turn into terrain",
            Command::Hide { hide: true, .. } => "Hide",
            Command::Hide { .. } => "Show",
            Command::LeaveHidden { .. } => "Change what is built",
            Command::AddGroup { .. } => "New group",
            Command::PutInGroup { group: None, .. } => "Take out of group",
            Command::PutInGroup { .. } => "Put in group",
            Command::ChangeGroup { .. } => "Change group",
            Command::MoveGroup { .. } => "Move group",
            Command::RemoveGroup { .. } => "Remove group",
        }
    }
}

pub struct Applied {
    pub map: Document,
    /// New and changed things.
    pub changed: HashSet<u32>,
    /// Things that are gone or replaced.
    pub removed: HashSet<u32>,
    /// What should be selected afterwards, when that is something else than before.
    pub select: Option<Vec<u32>>,
}

const GONE: &str = "That is not in the map any more.";
const SMALL: &str = "Make the shape a bit bigger.";
const TERRAIN: &str = "Terrain can only be moved for now, not reshaped.";

/// The smallest map that works: a sealed editor file with nothing in it.
pub fn new_map() -> Document {
    let text = "versioninfo\n{\n\t\"editorversion\" \"400\"\n\t\"editorbuild\" \"8000\"\n\t\"mapversion\" \"1\"\n\
        \t\"formatversion\" \"100\"\n\t\"prefab\" \"0\"\n}\nvisgroups\n{\n}\nworld\n{\n\t\"id\" \"1\"\n\
        \t\"mapversion\" \"1\"\n\t\"classname\" \"worldspawn\"\n\t\"skyname\" \"painted\"\n\
        \t\"maxpropscreenwidth\" \"-1\"\n\t\"detailvbsp\" \"detail.vbsp\"\n\
        \t\"detailmaterial\" \"detail/detailsprites\"\n}\ncameras\n{\n\t\"activecamera\" \"-1\"\n}\n\
        cordon\n{\n\t\"mins\" \"(-1024 -1024 -1024)\"\n\t\"maxs\" \"(1024 1024 1024)\"\n\t\"active\" \"0\"\n}\n";
    Document::parse(text.replace('\n', "\r\n").as_bytes()).expect("our own text is a map")
}

struct Edit {
    out: Applied,
    ids: Ids,
    line: &'static str,
}

pub fn apply(map: &Document, command: &Command) -> Result<Applied, String> {
    let mut batch = Batch::new(map);
    batch.run(command)?;
    Ok(batch.finish())
}

/// Many commands that become one change, such as everything a script does.
pub struct Batch {
    edit: Edit,
    changed: HashSet<u32>,
}

impl Batch {
    pub fn new(map: &Document) -> Batch {
        let out = Applied {
            map: map.clone(),
            changed: HashSet::new(),
            removed: HashSet::new(),
            select: None,
        };
        Batch {
            edit: Edit {
                out,
                ids: Ids::new(map),
                line: map.line(),
            },
            changed: HashSet::new(),
        }
    }

    /// The map as it is so far.
    pub fn map(&self) -> &Document {
        &self.edit.out.map
    }

    /// Gives back what the command made or changed. After an error the batch must not be used:
    /// part of the command may have been done.
    pub fn run(&mut self, command: &Command) -> Result<Vec<u32>, String> {
        let e = &mut self.edit;
        e.out.select = None;
        e.run(command)?;
        for key in &e.out.changed {
            let Some(b) = e.out.map.find(*key) else {
                continue;
            };
            let own = b.name().eq_ignore_ascii_case("solid").then_some(b);
            // Changing a setting or a texture must still work on brushes that were already odd.
            if own.is_some() && command.moves_sides()
                || matches!(command, Command::Transform { .. } | Command::Each { .. })
            {
                let parts = b.blocks("hidden").flat_map(|h| h.blocks("solid"));
                for solid in own.into_iter().chain(b.blocks("solid")).chain(parts) {
                    check(solid)?;
                }
            }
        }
        let now: Vec<u32> = e.out.changed.drain().collect();
        self.changed.extend(&now);
        self.changed.retain(|k| !e.out.removed.contains(k));
        Ok(e.out.select.clone().unwrap_or(now))
    }

    pub fn finish(self) -> Applied {
        Applied {
            changed: self.changed,
            ..self.edit.out
        }
    }
}

impl Command {
    fn moves_sides(&self) -> bool {
        !matches!(
            self,
            Command::Paint { .. }
                | Command::SwapMaterial { .. }
                | Command::Texture { .. }
                | Command::FitTexture { .. }
                | Command::AlignTexture { .. }
                | Command::SetValues { .. }
                | Command::Link { .. }
                | Command::Tie { .. }
                | Command::Make { .. }
                | Command::Untie { .. }
                | Command::Duplicate { .. }
                | Command::Sculpt(_)
                | Command::PaintLand { .. }
                | Command::Path(_)
                | Command::Bend { .. }
                | Command::Hide { .. }
                | Command::LeaveHidden { .. }
                | Command::AddGroup { .. }
                | Command::PutInGroup { .. }
                | Command::ChangeGroup { .. }
                | Command::MoveGroup { .. }
                | Command::RemoveGroup { .. }
        )
    }
}

impl Edit {
    fn link(&mut self, links: &Links) -> Result<(), String> {
        let line = self.line;
        let b = self.out.map.find_mut(links.key).ok_or(GONE)?;
        if b.name().eq_ignore_ascii_case("solid") {
            return Err(
                "A plain brush can't set anything off. Make it a button or a door first.".into(),
            );
        }
        if let Some(name) = &links.name {
            match name.trim() {
                "" => b.remove("targetname"),
                name => b.set("targetname", name),
            }
        }
        if let Some(outputs) = &links.outputs {
            let bad = |s: &str| s.contains(['"', '\n', '\r']);
            if outputs
                .iter()
                .any(|(k, v)| k.trim().is_empty() || bad(k) || bad(v))
            {
                return Err("A link can't have quotes in it.".into());
            }
            b.children.retain(
                |n| !matches!(n, Node::Block(c) if c.name().eq_ignore_ascii_case("connections")),
            );
            if !outputs.is_empty() {
                let mut c = Block::new("connections", 1, line);
                outputs.iter().for_each(|(k, v)| c.add(k, v));
                // Before the brushes, where Hammer puts it.
                let at = b.children.iter().position(|n| matches!(n, Node::Block(_)));
                let at = at.unwrap_or(b.children.len());
                b.children.insert(at, Node::Block(c.into()));
            }
        }
        self.out.changed.insert(links.key);
        Ok(())
    }

    fn run(&mut self, command: &Command) -> Result<(), String> {
        match command {
            Command::AddBlock {
                low,
                high,
                material,
            } => self.add_block(*low, *high, material),
            Command::AddEntity {
                class,
                origin,
                values,
            } => {
                let key = self.entity(class, *origin, values);
                self.made(vec![key]);
                Ok(())
            }
            Command::AddEntities { list } => {
                let made = list.iter();
                let made = made.map(|e| self.entity(&e.class, e.origin, &e.values));
                let made = made.collect();
                self.made(made);
                Ok(())
            }
            Command::Each { list } => {
                for step in list {
                    let b = self.out.map.find_mut(step.key).ok_or(GONE)?;
                    turn::block(b, &step.matrix, true)?;
                    if let Some(class) = &step.class {
                        b.set("classname", class);
                        // Without this it has no shape to bump into.
                        if class.starts_with("prop_dynamic") {
                            b.set("solid", "6");
                        }
                    }
                    self.out.changed.insert(step.key);
                }
                Ok(())
            }
            Command::Delete { keys } => {
                for k in keys {
                    self.remove(*k)?;
                }
                self.out.select = Some(Vec::new());
                Ok(())
            }
            Command::Duplicate { keys, by } => self.duplicate(keys, *by),
            Command::Transform {
                keys,
                matrix,
                texture_lock,
            } => {
                for k in keys {
                    let b = self.out.map.find_mut(*k).ok_or(GONE)?;
                    turn::block(b, matrix, *texture_lock)?;
                    self.out.changed.insert(*k);
                }
                Ok(())
            }
            Command::PushFace { face, by } => self.push_face(*face, *by),
            Command::Extrude { face, by } => {
                let solid = self.out.map.find(face.key).ok_or(GONE)?;
                let (corners, _) = shape::face(solid, face.side)?;
                let side = solid.blocks("side").nth(face.side).ok_or(GONE)?;
                let material = side.get("material").unwrap_or_default();
                if *by <= 0.0 {
                    return self.push_face(*face, *by);
                }
                self.draw_on_face(*face, &corners, *by, &material)
            }
            Command::DrawOnFace {
                face,
                corners,
                by,
                material,
            } => self.draw_on_face(*face, corners, *by, material),
            Command::Cut {
                keys,
                point,
                normal,
            } => self.cut(keys, *point, *normal),
            Command::CutOut { keys, low, high } => self.cut_out(keys, *low, *high),
            Command::Hollow { keys, wall } => self.hollow(keys, *wall),
            Command::Room {
                low,
                high,
                wall,
                material,
            } => {
                self.add_block(*low, *high, material)?;
                let block = self.out.select.take().unwrap_or_default();
                self.hollow(&block, *wall)?;
                block.iter().for_each(|k| {
                    self.out.changed.remove(k);
                });
                Ok(())
            }
            Command::Opening { face, corners } => self.opening(*face, corners),
            Command::Stairs {
                low,
                high,
                up,
                material,
            } => self.stairs(*low, *high, *up, material),
            Command::Ramp {
                low,
                high,
                up,
                material,
            } => self.ramp(*low, *high, *up, material),
            Command::AddShape { points, material } => {
                let shape = shape::around(points, material)?;
                let shape = solid(&shape, &mut self.ids, self.line)?.ok_or(SMALL)?;
                let keys = self.add_to_world(vec![shape])?;
                self.made(keys);
                Ok(())
            }
            Command::AddSolids { list } => {
                let mut new = Vec::new();
                for sides in list {
                    let flats: Vec<Flat> = sides
                        .iter()
                        .filter_map(|s| {
                            let mut flat = Flat {
                                points: s.points,
                                ..Flat::new(s.points[0], [0.0, 0.0, 1.0], &s.material)
                            };
                            let normal = flat.normal()?;
                            let (u, v) = s.axes.map_or_else(|| world_axes(normal), |[u, v]| (u, v));
                            (flat.u, flat.v) = (u, v);
                            Some(flat)
                        })
                        .collect();
                    // Slivers are not worth stopping for.
                    if let Ok(Some(shape)) = solid(&flats, &mut self.ids, self.line) {
                        new.push(shape);
                    }
                }
                if new.is_empty() {
                    return Err(SMALL.into());
                }
                let keys = self.add_to_world(new)?;
                self.made(keys);
                Ok(())
            }
            Command::SwapMaterial { keys, from, to } => {
                let mut faces = Vec::new();
                for k in keys {
                    let b = self.out.map.find(*k).ok_or(GONE)?;
                    for s in solids_of(b) {
                        for (side, b) in s.blocks("side").enumerate() {
                            let has = b.get("material");
                            if has.is_some_and(|m| m.replace('\\', "/").eq_ignore_ascii_case(from))
                            {
                                faces.push(FaceId { key: s.key(), side });
                            }
                        }
                    }
                }
                self.each_side(&faces, |side, _| side.set("material", to))
            }
            Command::Paint {
                faces,
                keys,
                material,
            } => {
                let mut faces = faces.clone();
                for k in keys {
                    let b = self.out.map.find(*k).ok_or(GONE)?;
                    let each = |s: &Block| {
                        let key = s.key();
                        (0..s.blocks("side").count()).map(move |side| FaceId { key, side })
                    };
                    faces.extend(solids_of(b).into_iter().flat_map(each));
                }
                if faces.is_empty() {
                    return Err("Select a brush or a face to put the material on.".into());
                }
                self.each_side(&faces, |side, _| side.set("material", material))
            }
            Command::Texture {
                faces,
                shift,
                scale,
                turn,
            } => self.each_side(faces, |side, normal| {
                for (i, key) in ["uaxis", "vaxis"].into_iter().enumerate() {
                    let mut a = Axis::read(side.get(key));
                    a.shift = shift[i].unwrap_or(a.shift);
                    a.scale = scale[i].filter(|s| *s != 0.0).unwrap_or(a.scale);
                    if *turn != 0.0 {
                        a.dir = turn::around(a.dir, normal, turn.to_radians());
                    }
                    write_axis(side, key, &a);
                }
                if *turn != 0.0 {
                    let old = side.get("rotation").and_then(|r| r.trim().parse().ok());
                    side.set(
                        "rotation",
                        &number((old.unwrap_or(0.0) + turn).rem_euclid(360.0)),
                    );
                }
            }),
            Command::FitTexture {
                faces,
                size,
                start,
                straight,
            } => {
                if *straight {
                    self.straighten(faces)?;
                }
                self.fit(faces, *size, *start)
            }
            Command::AlignTexture { faces } => self.straighten(faces),
            Command::SetValues { keys, values } => {
                for k in keys {
                    let b = self.out.map.find_mut(*k).ok_or(GONE)?;
                    if b.name().eq_ignore_ascii_case("solid") {
                        return Err("Only entities have settings.".into());
                    }
                    for (key, value) in values {
                        if key.trim().is_empty() || key == "id" {
                            return Err("That setting cannot be changed.".into());
                        }
                        if value.is_empty() && key != "classname" {
                            b.remove(key);
                        } else if !value.is_empty() {
                            b.set(key, value);
                        }
                    }
                    self.out.changed.insert(*k);
                }
                Ok(())
            }
            Command::Link { list } => list.iter().try_for_each(|l| self.link(l)),
            Command::Tie { keys, class } => self.tie(keys, class),
            Command::Make {
                keys,
                class,
                values,
                material,
            } => {
                self.tie(keys, class)?;
                let made = self.out.select.clone().unwrap_or_default();
                if let Some(material) = material {
                    self.run(&Command::Paint {
                        faces: Vec::new(),
                        keys: made.clone(),
                        material: material.clone(),
                    })?;
                }
                self.run(&Command::SetValues {
                    keys: made,
                    values: values.clone(),
                })
            }
            Command::All { list } => list.iter().try_for_each(|c| self.run(c)),
            Command::Untie { keys } => self.untie(keys),
            Command::AddLand(land) => self.add_land(land),
            Command::Sculpt(stroke) => {
                let keys = land::sculpt(&mut self.out.map, stroke)?;
                self.out.changed.extend(keys);
                Ok(())
            }
            Command::PaintLand { keys, steep, low } => {
                let keys = land::paint(&mut self.out.map, keys, *steep, *low)?;
                self.out.changed.extend(keys);
                Ok(())
            }
            Command::Path(path) => {
                let keys = land::path(&mut self.out.map, path)?;
                self.out.changed.extend(keys);
                Ok(())
            }
            Command::Bend { faces } => {
                if faces.is_empty() {
                    return Err("Select the side that should become terrain.".into());
                }
                for f in faces {
                    // The game does not allow it on doors and such.
                    let owner = self.out.map.owner(f.key).and_then(|k| self.out.map.find(k));
                    if owner.is_some_and(|b| b.name().eq_ignore_ascii_case("entity")) {
                        return Err("Only plain brushes can become terrain, not entities.".into());
                    }
                    let solid = self.out.map.find_mut(f.key).ok_or(GONE)?;
                    land::bend(solid, f.side, self.line)?;
                    self.out.changed.insert(f.key);
                }
                self.out.select = Some(Vec::new());
                Ok(())
            }
            Command::Hide { keys, hide } => self.hide(keys, *hide),
            Command::LeaveHidden { on } => {
                self.out.map.leave_hidden_out(*on);
                Ok(())
            }
            Command::AddGroup { name, keys, parent } => self.add_group(name, keys, *parent),
            Command::PutInGroup { keys, group, also } => self.put_in_group(keys, *group, *also),
            Command::ChangeGroup { group, name, color } => {
                self.change_group(*group, name.as_deref(), color.as_deref())
            }
            Command::MoveGroup { group, parent } => self.move_group(*group, *parent),
            Command::RemoveGroup { group } => self.remove_group(*group),
        }
    }

    fn add_land(&mut self, land: &Land) -> Result<(), String> {
        let made = land.make(&mut self.ids, self.line)?;
        let mut keys = self.add_to_world(made.ground)?;
        keys.extend(self.add_to_world(made.shell)?);
        if land.ready {
            let classes: HashSet<String> = self
                .out
                .map
                .blocks("entity")
                .filter_map(|e| e.get("classname"))
                .collect();
            let painted = self.out.map.blocks("world").next();
            let painted = painted.and_then(|w| w.get("skyname"));
            let painted = painted.is_some_and(|s| s.eq_ignore_ascii_case("painted"));
            let [x, y, z] = made.start;
            let sun: &[(&str, &str)] = &[
                ("_light", "255 243 220 500"),
                ("_ambient", "178 201 232 190"),
                ("_lightHDR", "-1 -1 -1 1"),
                ("_ambientHDR", "-1 -1 -1 1"),
                ("angles", "0 215 0"),
                ("pitch", "-48"),
                ("SunSpreadAngle", "3"),
            ];
            let all = [
                ("info_player_start", 0.0, &[("angles", "0 0 0")][..], true),
                ("light_environment", 256.0, sun, true),
                // The painted sky of Garry's Mod takes its colours from this.
                ("env_skypaint", 288.0, &[], painted),
            ];
            for (class, above, values, wanted) in all {
                if wanted && !classes.contains(class) {
                    let own = |(k, v): &(&str, &str)| (k.to_string(), v.to_string());
                    let values: Vec<_> = values.iter().map(own).collect();
                    keys.push(self.entity(class, [x, y, z + above], &values));
                }
            }
        }
        self.out.changed.extend(&keys);
        self.out.select = Some(keys);
        Ok(())
    }

    fn entity(&mut self, class: &str, origin: Vec3, values: &[(String, String)]) -> u32 {
        let mut e = Block::new("entity", 0, self.line);
        e.set("id", &self.ids.next());
        e.set("classname", class);
        values.iter().for_each(|(k, v)| e.set(k, v));
        e.set("origin", &spaced(origin));
        let key = e.key();
        self.out.map.add_entity(e);
        key
    }

    fn made(&mut self, keys: Vec<u32>) {
        self.out.changed.extend(&keys);
        self.out.select = Some(keys);
    }

    fn remove(&mut self, key: u32) -> Result<(), String> {
        let owner = self.out.map.owner(key);
        self.out.map.replace(key, Vec::new()).ok_or(GONE)?;
        self.out.removed.insert(key);
        self.out.changed.remove(&key);
        self.touch_owner(owner);
        Ok(())
    }

    /// The entity a changed brush belongs to is drawn again too. One with no brushes left goes away.
    fn touch_owner(&mut self, owner: Option<u32>) {
        let Some(key) = owner else {
            return;
        };
        let Some(b) = self
            .out
            .map
            .find(key)
            .filter(|b| b.name().eq_ignore_ascii_case("entity"))
        else {
            return;
        };
        if solids_of(b).is_empty() {
            self.out.map.replace(key, Vec::new());
            self.out.removed.insert(key);
            self.out.changed.remove(&key);
        } else {
            self.out.changed.insert(key);
        }
    }

    /// Puts new brushes in the world.
    fn add_to_world(&mut self, solids: Vec<Block>) -> Result<Vec<u32>, String> {
        let world = self.out.map.blocks("world").next().map(Block::key);
        let world = self
            .out
            .map
            .find_mut(world.ok_or("This map has no world.")?)
            .ok_or(GONE)?;
        // Brushes come before the world's other sections, as Hammer writes them.
        let after = world.children.iter().rposition(|n| match n {
            Node::Pair { .. } => true,
            Node::Block(b) => b.name().eq_ignore_ascii_case("solid"),
        });
        let at = after.map_or(0, |n| n + 1);
        let keys = solids.iter().map(Block::key).collect();
        let solids = solids.into_iter().map(|s| Node::Block(s.into()));
        world.children.splice(at..at, solids);
        Ok(keys)
    }

    fn add_block(&mut self, low: Vec3, high: Vec3, material: &str) -> Result<(), String> {
        let block = self.block(low, high, material)?;
        let keys = self.add_to_world(vec![block])?;
        self.made(keys);
        Ok(())
    }

    fn block(&mut self, low: Vec3, high: Vec3, material: &str) -> Result<Block, String> {
        let (low, high) = in_order(low, high);
        let mut flats = Vec::new();
        // Top first, like Hammer.
        for i in [2, 1, 0] {
            let mut n = [0.0; 3];
            n[i] = 1.0;
            flats.push(Flat::new(high, n, material));
            n[i] = -1.0;
            flats.push(Flat::new(low, n, material));
        }
        let block = solid(&flats, &mut self.ids, self.line)?;
        block.ok_or("Make the block a bit bigger.".into())
    }

    fn stairs(&mut self, low: Vec3, high: Vec3, up: Way, material: &str) -> Result<(), String> {
        let (low, high) = in_order(low, high);
        let axis = up.axis.min(1);
        let (long, tall) = (high[axis] - low[axis], high[2] - low[2]);
        // Players can walk up steps of 18, but 8 feels like real stairs.
        let steps = (tall / 8.0).round().clamp(1.0, 256.0);
        if long / steps < 1.0 {
            return Err("These stairs are too steep. Make them longer.".into());
        }
        let mut made = Vec::new();
        for i in 0..steps as usize {
            let (from, to) = (i as f64 / steps, (i + 1) as f64 / steps);
            let (from, to) = if up.back {
                (1.0 - to, 1.0 - from)
            } else {
                (from, to)
            };
            let (mut l, mut h) = (low, high);
            l[axis] = low[axis] + long * from;
            h[axis] = low[axis] + long * to;
            h[2] = low[2] + tall * (i + 1) as f64 / steps;
            made.push(self.block(l, h, material)?);
        }
        let keys = self.add_to_world(made)?;
        self.out.changed.extend(&keys);
        // Detail, so all those steps don't slow down compiling, and they move as one thing.
        self.tie(&keys, "func_detail")
    }

    fn ramp(&mut self, low: Vec3, high: Vec3, up: Way, material: &str) -> Result<(), String> {
        let (low, high) = in_order(low, high);
        let axis = up.axis.min(1);
        let end = if up.back { -1.0 } else { 1.0 };
        let mut slope = [0.0, 0.0, high[axis] - low[axis]];
        slope[axis] = -end * (high[2] - low[2]);
        let slope = unit(slope).ok_or("Make the ramp a bit bigger.")?;
        let mut flats = vec![
            Flat::new(high, slope, material),
            Flat::new(low, [0.0, 0.0, -1.0], material),
        ];
        // The slope goes through the top of the far end.
        if up.back {
            let mut top = high;
            top[axis] = low[axis];
            flats[0] = Flat::new(top, slope, material);
        }
        for (i, way) in [(axis, end), (1 - axis, 1.0), (1 - axis, -1.0)] {
            let mut n = [0.0; 3];
            n[i] = way;
            flats.push(Flat::new(if way > 0.0 { high } else { low }, n, material));
        }
        let ramp = solid(&flats, &mut self.ids, self.line)?.ok_or("Make the ramp a bit bigger.")?;
        let keys = self.add_to_world(vec![ramp])?;
        self.made(keys);
        Ok(())
    }

    fn opening(&mut self, face: FaceId, corners: &[Vec3]) -> Result<(), String> {
        const THICKEST: f64 = 128.0;
        if corners.len() < 3 {
            return Err("Make the shape a bit bigger.".into());
        }
        let middle = mul(
            corners.iter().fold([0.0; 3], |a, b| add(a, *b)),
            1.0 / corners.len() as f64,
        );
        let mut next = Some(face);
        let mut gone = 0.0;
        while let Some(face) = next.take() {
            let solid = self.out.map.find(face.key).ok_or(GONE)?;
            let (on, normal) = shape::face(solid, face.side)?;
            let back = sides(solid)
                .iter()
                .flat_map(|(_, s)| &s.corners)
                .map(|c| dot(sub(on[0], *c), normal))
                .fold(0.0, f64::max);
            gone += back;
            if gone > THICKEST {
                return Err("This wall is too thick for an opening.".into());
            }
            let side = solid.blocks("side").nth(face.side).ok_or(GONE)?;
            let material = side.get("material").unwrap_or_default();
            self.draw_on_face(face, corners, -back, &material)?;
            // Rooms side by side have two walls. Look for one that starts where this one ended.
            let end = add(on[0], mul(normal, -back));
            let through = add(middle, mul(normal, dot(sub(end, middle), normal)));
            let world = self.out.map.blocks("world").flat_map(|w| w.blocks("solid"));
            next = world.into_iter().find_map(|s| {
                let all = sides(s);
                let faces = |p: &scene::brush::Side| {
                    p.corners.first().is_some_and(|c| {
                        dot(p.normal, normal) > 0.999 && dot(sub(*c, end), normal).abs() < 0.05
                    })
                };
                let side = all.iter().position(|(_, p)| faces(p))?;
                let holds = all.iter().all(|(_, p)| {
                    p.corners
                        .first()
                        .is_some_and(|c| dot(sub(through, *c), p.normal) < 0.05)
                });
                (holds && !has_terrain(s)).then_some(FaceId { key: s.key(), side })
            });
        }
        self.out.select = Some(Vec::new());
        Ok(())
    }

    fn duplicate(&mut self, keys: &[u32], by: Vec3) -> Result<(), String> {
        let mut made = Vec::new();
        for k in keys {
            let mut copy = self.out.map.find(*k).ok_or(GONE)?.clone();
            copy.renew();
            self.ids.renew(&mut copy);
            turn::block(&mut copy, &turn::shift(by), true)?;
            made.push(copy.key());
            if copy.name().eq_ignore_ascii_case("entity") {
                self.out.map.add_entity(copy);
            } else {
                let owner = self.out.map.owner(*k);
                let old = self.out.map.find(*k).ok_or(GONE)?.clone();
                self.out.map.replace(*k, vec![old, copy]);
                self.touch_owner(owner);
            }
        }
        // A copy of something hidden would be nowhere to be seen.
        for k in &made {
            self.out.map.show(*k);
        }
        self.made(made);
        Ok(())
    }

    fn push_face(&mut self, face: FaceId, by: f64) -> Result<(), String> {
        let owner = self.out.map.owner(face.key);
        let solid = self.out.map.find_mut(face.key).ok_or(GONE)?;
        if has_terrain(solid) {
            return Err(TERRAIN.into());
        }
        let (_, normal) = shape::face(solid, face.side)?;
        let side = solid.blocks_mut("side").nth(face.side).ok_or(GONE)?;
        let mut flat = Flat::read(side).ok_or("This brush is already damaged.")?;
        flat.points = flat.points.map(|p| add(p, mul(normal, by)));
        side.set("plane", &shape::points(flat.points));
        forget_corners(solid);
        self.out.changed.insert(face.key);
        self.touch_owner(owner);
        Ok(())
    }

    fn draw_on_face(
        &mut self,
        face: FaceId,
        corners: &[Vec3],
        by: f64,
        material: &str,
    ) -> Result<(), String> {
        let solid = self.out.map.find(face.key).ok_or(GONE)?;
        if has_terrain(solid) {
            return Err(TERRAIN.into());
        }
        let (on, normal) = shape::face(solid, face.side)?;
        let flats = flats(solid)?;
        let level = |p: Vec3| add(p, mul(normal, dot(normal, sub(on[0], p))));
        let corners: Vec<Vec3> = corners.iter().map(|p| level(*p)).collect();
        // A shape with no width would cut a slot that never ends.
        if size(&corners) < 0.5 || by.abs() < 0.01 {
            return Err("Make the shape a bit bigger.".into());
        }
        let looks = &flats[face.side];
        // Sides of the drawn shape, facing away from its middle.
        let middle = mul(
            corners.iter().fold([0.0; 3], |a, b| add(a, *b)),
            1.0 / corners.len() as f64,
        );
        let mut around = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let along = sub(corners[(i + 1) % corners.len()], *a);
            let Some(mut n) = unit(cross(along, normal)) else {
                continue;
            };
            if dot(n, sub(middle, *a)) > 0.0 {
                n = mul(n, -1.0);
            }
            around.push(Flat {
                light: looks.light.clone(),
                ..Flat::new(*a, n, material)
            });
        }
        if around.len() < 3 {
            return Err("Make the shape a bit bigger.".into());
        }
        if by > 0.0 {
            let (tip, base) = (add(on[0], mul(normal, by)), on[0]);
            let top = Flat {
                u: looks.u,
                v: looks.v,
                ..Flat::new(tip, normal, material)
            };
            let mut all = vec![top, Flat::new(base, mul(normal, -1.0), material)];
            all.extend(around);
            let new = shape::solid(&all, &mut self.ids, self.line)?
                .ok_or("Make the shape a bit bigger.")?;
            // It joins the same entity, so pulling on a door makes a bigger door.
            let key = new.key();
            let owner = self.out.map.owner(face.key);
            let old = self.out.map.find(face.key).ok_or(GONE)?.clone();
            let mut new = new;
            groups::inherit(&mut new, &old);
            self.out.map.replace(face.key, vec![old, new]);
            self.touch_owner(owner);
            self.made(vec![key]);
            return Ok(());
        }
        // A hole: slice off everything outside the drawn shape, then drop what is inside it.
        let floor = Flat::new(add(on[0], mul(normal, by)), normal, material);
        let mut parts = Vec::new();
        let mut inside = flats.clone();
        for cut in around.into_iter().chain([floor.flipped()]) {
            let (front, back) = split(&inside, &cut, &mut self.ids, self.line)?;
            parts.extend(front);
            let Some(back) = back else {
                return Err("The hole must be on this side of the brush.".into());
            };
            inside = shape::flats(&back)?;
        }
        if parts.is_empty() {
            return Err("That would remove the whole brush.".into());
        }
        self.swap(face.key, parts)
    }

    /// Replaces a brush with others, in the same entity.
    fn swap(&mut self, key: u32, mut parts: Vec<Block>) -> Result<(), String> {
        let owner = self.out.map.owner(key);
        let old = self.out.map.find(key).ok_or(GONE)?;
        parts.iter_mut().for_each(|p| groups::inherit(p, old));
        let keys: Vec<u32> = parts.iter().map(Block::key).collect();
        self.out.map.replace(key, parts).ok_or(GONE)?;
        self.out.removed.insert(key);
        self.touch_owner(owner);
        self.out.changed.extend(&keys);
        self.out.select.get_or_insert_default().extend(keys);
        Ok(())
    }

    fn cut(&mut self, keys: &[u32], point: Vec3, normal: Vec3) -> Result<(), String> {
        let normal = unit(normal).ok_or("Draw a longer line.")?;
        let mut any = false;
        for key in self.brushes(keys)? {
            let solid = self.out.map.find(key).ok_or(GONE)?;
            if has_terrain(solid) {
                return Err(TERRAIN.into());
            }
            let flats = flats(solid)?;
            // The new sides look like the biggest side of the brush.
            let all = sides(solid);
            let main = all
                .iter()
                .max_by(|a, b| size(&a.1.corners).total_cmp(&size(&b.1.corners)));
            let material = main
                .and_then(|(b, _)| b.get("material"))
                .unwrap_or_default();
            let cut = Flat::new(point, normal, &material);
            if let (Some(a), Some(b)) = split(&flats, &cut, &mut self.ids, self.line)? {
                self.swap(key, vec![a, b])?;
                any = true;
            } else {
                self.out.select.get_or_insert_default().push(key);
            }
        }
        any.then_some(())
            .ok_or("The cut does not go through what is selected.".into())
    }

    fn cut_out(&mut self, keys: &[u32], low: Vec3, high: Vec3) -> Result<(), String> {
        let (low, high) = in_order(low, high);
        if (0..3).any(|n| high[n] - low[n] < 0.5) {
            return Err("Make the hole a bit bigger.".into());
        }
        let mut any = false;
        for key in self.brushes(keys)? {
            let solid = self.out.map.find(key).ok_or(GONE)?;
            let all = sides(solid);
            let corners = || all.iter().flat_map(|(_, s)| &s.corners);
            let near = |n: usize| {
                let least = corners().map(|c| c[n]).fold(f64::MAX, f64::min);
                let most = corners().map(|c| c[n]).fold(f64::MIN, f64::max);
                least < high[n] - 0.05 && most > low[n] + 0.05
            };
            if !(0..3).all(near) {
                continue;
            }
            if has_terrain(solid) {
                return Err(TERRAIN.into());
            }
            let main = all
                .iter()
                .max_by(|a, b| size(&a.1.corners).total_cmp(&size(&b.1.corners)));
            let material = main.and_then(|(b, _)| b.get("material"));
            let material = material.unwrap_or_default();
            let mut inside = flats(solid)?;
            let mut parts = Vec::new();
            let mut touched = true;
            for (n, end) in (0..3).flat_map(|n| [(n, 1.0), (n, -1.0)]) {
                let mut normal = [0.0; 3];
                normal[n] = end;
                let at = if end > 0.0 { high } else { low };
                let cut = Flat::new(at, normal, &material);
                let (front, back) = split(&inside, &cut, &mut self.ids, self.line)?;
                let Some(back) = back else {
                    // A slanted brush can miss the box although its corners are around it.
                    touched = false;
                    break;
                };
                parts.extend(front);
                inside = shape::flats(&back)?;
            }
            if !touched {
                continue;
            }
            any = true;
            if parts.is_empty() {
                self.remove(key)?;
                self.out.select.get_or_insert_default();
            } else {
                self.swap(key, parts)?;
            }
        }
        any.then_some(())
            .ok_or("There is nothing to cut in that place.".into())
    }

    fn hollow(&mut self, keys: &[u32], wall: f64) -> Result<(), String> {
        if wall < 1.0 {
            return Err("Walls must be at least 1 unit thick.".into());
        }
        let brushes = self.brushes(keys)?;
        if brushes.is_empty() {
            return Err("Select a block to turn into a room.".into());
        }
        for key in brushes {
            let solid = self.out.map.find(key).ok_or(GONE)?;
            if has_terrain(solid) {
                return Err(TERRAIN.into());
            }
            let mut inside = flats(solid)?;
            let mut walls = Vec::new();
            // Slice one wall off each side. What is left in the middle is the room.
            for flat in inside.clone() {
                let n = flat.normal().ok_or(GONE)?;
                let mut cut = Flat {
                    u: flat.u,
                    v: flat.v,
                    light: flat.light.clone(),
                    ..flat.clone()
                };
                cut.points = flat.points.map(|p| sub(p, mul(n, wall)));
                let (front, back) = split(&inside, &cut, &mut self.ids, self.line)?;
                let (Some(front), Some(back)) = (front, back) else {
                    return Err("The walls are too thick for this block.".into());
                };
                walls.push(front);
                inside = shape::flats(&back)?;
            }
            self.swap(key, walls)?;
        }
        Ok(())
    }

    /// The brushes behind a selection. An entity stands for all of its brushes.
    fn brushes(&self, keys: &[u32]) -> Result<Vec<u32>, String> {
        let mut out = Vec::new();
        for k in keys {
            let b = self.out.map.find(*k).ok_or(GONE)?;
            out.extend(solids_of(b).iter().map(|s| s.key()));
        }
        Ok(out)
    }

    fn each_side(
        &mut self,
        faces: &[FaceId],
        change: impl Fn(&mut Block, Vec3),
    ) -> Result<(), String> {
        for f in faces {
            let owner = self.out.map.owner(f.key);
            let solid = self.out.map.find_mut(f.key).ok_or(GONE)?;
            let side = solid.blocks_mut("side").nth(f.side).ok_or(GONE)?;
            let normal = scene::brush::plane(side).map_or([0.0, 0.0, 1.0], |p| p.0);
            change(side, normal);
            self.out.changed.insert(f.key);
            self.touch_owner(owner);
        }
        Ok(())
    }

    fn straighten(&mut self, faces: &[FaceId]) -> Result<(), String> {
        self.each_side(faces, |side, normal| {
            let (u, v) = world_axes(normal);
            write_axis(side, "uaxis", &u);
            write_axis(side, "vaxis", &v);
            side.set("rotation", "0");
        })
    }

    fn fit(&mut self, faces: &[FaceId], size: [f64; 2], start: [f64; 2]) -> Result<(), String> {
        for f in faces {
            let solid = self.out.map.find(f.key).ok_or(GONE)?;
            let (corners, _) = shape::face(solid, f.side)?;
            self.each_side(&[*f], |side, _| {
                for (i, key) in ["uaxis", "vaxis"].into_iter().enumerate() {
                    let mut a = Axis::read(side.get(key));
                    let along = corners.iter().map(|c| dot(*c, a.dir));
                    let low = along.clone().fold(f64::MAX, f64::min);
                    let wide = along.fold(f64::MIN, f64::max) - low;
                    if wide > 0.01 && size[i].abs() > 0.01 {
                        a.scale = wide / size[i];
                        a.shift = start[i] - low / a.scale;
                        write_axis(side, key, &a);
                    }
                }
            })?;
        }
        Ok(())
    }

    fn tie(&mut self, keys: &[u32], class: &str) -> Result<(), String> {
        if class.trim().is_empty() {
            return Err("Pick what kind of entity to make.".into());
        }
        let brushes = self.brushes(keys)?;
        if brushes.is_empty() {
            return Err("Select brushes first.".into());
        }
        let mut e = Block::new("entity", 0, self.line);
        e.set("id", &self.ids.next());
        e.set("classname", class);
        let mut all = Vec::new();
        for k in brushes {
            let mut solid = self.out.map.find(k).ok_or(GONE)?.clone();
            all.extend(self.groups_with_owner(k));
            self.remove(k)?;
            // From now on the entity says which groups it is in.
            solid.mark_shown();
            groups::set(&mut solid, &[]);
            e.push(solid);
        }
        groups::set(&mut e, &all);
        let key = e.key();
        self.out.map.add_entity(e);
        self.made(vec![key]);
        Ok(())
    }

    fn untie(&mut self, keys: &[u32]) -> Result<(), String> {
        let mut made = Vec::new();
        for k in keys {
            let b = self.out.map.find(*k).ok_or(GONE)?;
            if b.name().eq_ignore_ascii_case("solid") {
                continue;
            }
            let mut solids: Vec<Block> = solids_of(b).into_iter().cloned().collect();
            let all = scene::groups_of(b);
            for s in &mut solids {
                s.mark_shown();
                let own = scene::groups_of(s).into_iter().chain(all.iter().copied());
                groups::set(s, &own.collect::<Vec<_>>());
            }
            if solids.is_empty() {
                return Err("This entity has no brushes.".into());
            }
            self.out.map.replace(*k, Vec::new());
            self.out.removed.insert(*k);
            made.extend(self.add_to_world(solids)?);
        }
        if made.is_empty() {
            return Err("These are already plain brushes.".into());
        }
        self.made(made);
        Ok(())
    }
}

fn in_order(a: Vec3, b: Vec3) -> (Vec3, Vec3) {
    (
        [0, 1, 2].map(|i| a[i].min(b[i])),
        [0, 1, 2].map(|i| a[i].max(b[i])),
    )
}

fn size(corners: &[Vec3]) -> f64 {
    let each = (2..corners.len()).map(|i| {
        let c = cross(sub(corners[i - 1], corners[0]), sub(corners[i], corners[0]));
        dot(c, c).sqrt()
    });
    each.sum()
}

/// The brush itself, or all brushes of an entity, hidden ones too.
fn solids_of(b: &Block) -> Vec<&Block> {
    if b.name().eq_ignore_ascii_case("solid") {
        return vec![b];
    }
    let hidden = b.children.iter().filter_map(|n| match n {
        Node::Block(h) if h.name().eq_ignore_ascii_case("hidden") => Some(h),
        _ => None,
    });
    let hidden = hidden.flat_map(|h| h.children.iter());
    let all = b.children.iter().chain(hidden).filter_map(|n| match n {
        Node::Block(s) if s.name().eq_ignore_ascii_case("solid") => Some(&**s),
        _ => None,
    });
    all.collect()
}
