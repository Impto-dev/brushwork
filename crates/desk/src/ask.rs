//! What each tool takes. The comments are what the helper reads.

use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::HashMap;

pub type Spot = [f64; 3];

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    /// Sizes, how to work, light, leaks, what makes a map good.
    Mapping,
    /// Every command, the ready-made scripts and examples.
    Scripts,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub topic: Topic,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct New {
    /// Throw away unsaved changes in the map that is open.
    #[serde(default)]
    pub discard: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// A name such as "castle", or a full path to a .vmf file.
    pub map: String,
    /// Throw away unsaved changes in the map that is open.
    #[serde(default)]
    pub discard: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Save {
    /// Name without folder, such as "castle". Leave out to keep the name the map has.
    pub name: Option<String>,
    /// Needed when another map already has this name.
    #[serde(default)]
    pub replace: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Describe {
    /// Only things with all these words in their class, name, texture, model or values.
    pub search: Option<String>,
    /// Everything about these things, with all values and sides.
    #[serde(default)]
    pub ids: Vec<u32>,
    /// Only things that touch this box: [[low x, y, z], [high x, y, z]].
    pub within: Option<[Spot; 2]>,
    /// Page of the list, from 1.
    #[serde(default = "one")]
    pub page: usize,
}

fn one() -> usize {
    1
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Script {
    /// What this makes, in two to six plain words, such as "Stairs down to the cellar". The person sees it in the list of steps. Always give it with code.
    pub label: Option<String>,
    /// Lua code. Plain lines are enough, such as map.room { ... }. No tool { } or build function needed.
    pub code: Option<String>,
    /// A ready-made script instead of code, such as "spiral_stairs". The guide lists them.
    pub name: Option<String>,
    /// For scripts that need a place: one spot, or both ends of a line or area.
    #[serde(default)]
    pub at: Vec<Spot>,
    /// Ids of things to work on. The script gets them from map.selected().
    #[serde(default)]
    pub select: Vec<u32>,
    /// Settings of the script by name.
    #[serde(default)]
    pub values: HashMap<String, serde_json::Value>,
    /// Texture for blocks that don't say which.
    pub texture: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    /// How many changes.
    #[serde(default = "one")]
    pub steps: usize,
    /// Bring changes back instead.
    #[serde(default)]
    pub redo: bool,
}

#[derive(Deserialize, JsonSchema, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// From above one corner. The best overview.
    #[default]
    Corner,
    /// A plan from above with coordinates.
    Top,
    /// A plan looking towards +Y with coordinates.
    Front,
    /// A plan looking towards -X with coordinates.
    Side,
    /// Through the eyes of a player at the player start.
    Start,
    /// From the place in "from", looking at "to".
    Camera,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    #[serde(default)]
    pub view: View,
    /// Where the camera is, for view "camera". A player's eyes are 64 above the floor.
    pub from: Option<Spot>,
    /// What the camera looks at, for view "camera".
    pub to: Option<Spot>,
    /// Direction the corner view comes from, in degrees: 45 is from +X +Y. Default 225.
    pub turn: Option<f64>,
    /// Leaves out everything above this height, to look into closed rooms. For a room with its floor at 0 and a ceiling at 128, use 120.
    pub cut: Option<f64>,
    /// Fills the picture with this box: [[low x, y, z], [high x, y, z]].
    pub within: Option<[Spot; 2]>,
    /// Shows these things in orange, and fills the picture with them unless within is given.
    #[serde(default)]
    pub ids: Vec<u32>,
    /// Writes ids on things and shows invisible ones such as triggers. Default: only without light.
    pub labels: Option<bool>,
    /// Shows roughly how the map's lights will look. Without it everything is evenly bright.
    #[serde(default)]
    pub light: bool,
    /// Width in pixels, 320 to 1600. The height is two thirds of it. Default 960.
    pub width: Option<usize>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Asset {
    Texture,
    Prop,
    /// Kinds of entity, such as doors, lights and triggers.
    Entity,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    pub kind: Asset,
    /// Words that must all be in the name, such as "brick wall". Without it you get the folders. For an entity, its exact class shows all its settings.
    #[serde(default)]
    pub search: String,
    /// Adds a sheet with pictures of the textures or props.
    #[serde(default)]
    pub pictures: bool,
    /// Page of the list, from 1.
    #[serde(default = "one")]
    pub page: usize,
}

#[derive(Deserialize, JsonSchema, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Quick,
    Best,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compile {
    #[serde(default)]
    pub quality: Quality,
}
