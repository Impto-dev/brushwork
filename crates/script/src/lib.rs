//! Runs small Lua tools that change a map.
//!
//! A script says what it is called and which settings it has, and its `build` function makes
//! changes through the same commands as the buttons. Everything one run does is one change, so
//! one undo removes it. Scripts can reach nothing but the open map: no files, no internet.

mod danger;
mod map;
mod settings;

use edit::{Applied, Batch};
use map::Run;
use mlua::{Error, Function, Lua, LuaOptions, StdLib, Value, VmState};
use scene::math::Vec3;
use serde::{Deserialize, Serialize};
use settings::Reader;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use vmf::Document;

pub use settings::Setting;

/// Scripts that come with the editor: a short name and the code.
pub const BUILT_IN: [(&str, &str); 5] = [
    ("spiral_stairs", include_str!("../tools/spiral_stairs.lua")),
    ("arch", include_str!("../tools/arch.lua")),
    ("fence", include_str!("../tools/fence.lua")),
    ("scatter_props", include_str!("../tools/scatter_props.lua")),
    ("swap_textures", include_str!("../tools/swap_textures.lua")),
];
/// Everything a script can use, in groups of `{ title, rows: [[code, meaning]] }`.
pub const COMMANDS: &str = include_str!("../commands.json");
/// What a new script starts as.
pub const NEW: &str = include_str!("../tools/new.lua");

const LONGEST: Duration = Duration::from_secs(3);
const MOST_MEMORY: usize = 128 << 20;
/// All a script can use from Lua itself. Anything that could read files or load code is left out.
const SAFE: [&str; 21] = [
    "_VERSION",
    "assert",
    "error",
    "getmetatable",
    "ipairs",
    "next",
    "pairs",
    "pcall",
    "rawequal",
    "rawget",
    "rawlen",
    "rawset",
    "select",
    "setmetatable",
    "tonumber",
    "tostring",
    "type",
    "math",
    "string",
    "table",
    "bit32",
];

/// What a script needs before it can start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// One spot on the floor: `build(at, s)`
    Point,
    /// A line along the floor: `build(from, to, s)`
    Line,
    /// A rectangle on the floor: `build(low, high, s)`
    Area,
    /// What is selected: `build(things, s)`
    Selection,
}

/// What a script says about itself.
#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    pub name: String,
    /// Who made it, if it says so.
    pub by: String,
    pub about: String,
    pub icon: String,
    pub place: Place,
    /// What the user should do, such as "Click where the stairs should go".
    pub tip: String,
    pub settings: Vec<Setting>,
}

/// Something went wrong in a script.
#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub line: Option<u32>,
    pub text: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "Line {line}: {}", self.text),
            None => write!(f, "{}", self.text),
        }
    }
}

/// How to run a script.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Call {
    /// The spot, or both ends of the line or rectangle.
    pub at: Vec<Vec3>,
    /// What is selected.
    pub keys: Vec<u32>,
    pub values: HashMap<String, serde_json::Value>,
    /// For blocks that do not say what they look like.
    pub material: String,
}

/// What the editor knows about a model.
#[derive(Debug, Clone, Copy)]
pub struct Model {
    /// How far it reaches below its own origin.
    pub low: f64,
    /// Made to stand still: `prop_static`.
    pub still: bool,
    /// Can be `prop_physics`.
    pub moves: bool,
}

/// Looks something up by the name of its file.
pub type Lookup<T> = Rc<dyn Fn(&str) -> Option<T>>;

/// The part of a texture that is worth showing, in pixels. Many doors have an unused black edge.
#[derive(Clone, Copy)]
pub struct Shown {
    pub start: [f64; 2],
    pub size: [f64; 2],
}

/// What a script may learn from the game's files.
#[derive(Clone)]
pub struct Game {
    pub model: Lookup<Model>,
    pub texture: Lookup<Shown>,
    /// Named parts of a texture, such as one window of a wall.
    pub parts: Lookup<Vec<(String, Shown)>>,
    pub settle: Settler,
}

/// How things come to rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Settle {
    /// Straight one way until it touches something.
    Rest { way: Toward, lean: bool },
    /// Falls and tumbles.
    Drop {
        bounce: f32,
        push: f32,
        /// Players can push it afterwards.
        pushed: bool,
        /// Another number gives another fall.
        again: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    Down,
    Up,
    /// The nearest wall.
    Wall,
}

/// What to change in the map, and how many things had nothing under them.
pub type Settled = Result<(Vec<edit::Step>, usize), String>;

pub type Settler = Rc<dyn Fn(&Document, &[u32], &Settle) -> Settled>;

pub struct Outcome {
    pub applied: Applied,
    /// What the script printed.
    pub log: Vec<String>,
    pub brushes: usize,
    pub entities: usize,
    /// Things that were there before and are different now, or gone.
    pub changed: usize,
}

/// Reads what a script is, without running its `build`.
pub fn read(code: &str) -> Result<Tool, Problem> {
    let (_lua, tool, _) = start(code, None)?;
    Ok(tool)
}

/// Runs a script on a copy of the map. One that somebody else made (`borrowed`) can't put anything
/// in the map that runs code in the game.
pub fn run(
    code: &str,
    map: &Document,
    call: &Call,
    game: Game,
    borrowed: bool,
) -> Result<Outcome, Problem> {
    let run = Rc::new(RefCell::new(Run::new(map, call, game)));
    let (lua, tool, build) = start(code, Some(run.clone()))?;
    let done = || -> mlua::Result<()> {
        let s = settings::values(&lua, &tool.settings, &call.values)?;
        let spot = |i: usize| {
            let p = call
                .at
                .get(i)
                .ok_or(Error::runtime("Click in the map first."))?;
            map::vector(*p)
        };
        run.borrow_mut().open = true;
        match tool.place {
            Place::Point => build.call::<()>((spot(0)?, s)),
            Place::Line => build.call::<()>((spot(0)?, spot(1)?, s)),
            Place::Area => {
                let (a, b) = (
                    *call.at.first().unwrap_or(&[0.0; 3]),
                    *call.at.get(1).unwrap_or(&[0.0; 3]),
                );
                let low: Vec3 = std::array::from_fn(|i| a[i].min(b[i]));
                let high: Vec3 = std::array::from_fn(|i| a[i].max(b[i]));
                spot(1)?;
                build.call::<()>((map::vector(low)?, map::vector(high)?, s))
            }
            Place::Selection => build.call::<()>((map::things(&call.keys), s)),
        }
    };
    let result = done().map_err(|e| problem(&e));
    // The first thing that went wrong in the map counts, even if the script carried on.
    let broken = run.borrow_mut().broken.take();
    if let Some(text) = broken {
        let line = result.err().and_then(|p| p.line);
        return Err(Problem { line, text });
    }
    result?;
    let done = run.borrow_mut().finish();
    if borrowed && danger::adds(map, &done.applied.map) {
        return Err(Problem {
            line: None,
            text: "This script was stopped. It puts code in the map that would run in Garry's Mod, and scripts from other people can't do that.".into(),
        });
    }
    Ok(done)
}

type Shared = Rc<RefCell<Run>>;

fn start(code: &str, run: Option<Shared>) -> Result<(Lua, Tool, Function), Problem> {
    let reader = Rc::new(RefCell::new(Reader::default()));
    let begin = || -> mlua::Result<(Lua, Function)> {
        let lua = Lua::new_with(
            StdLib::MATH | StdLib::STRING | StdLib::TABLE | StdLib::BIT | StdLib::VECTOR,
            LuaOptions::default(),
        )?;
        lua.set_memory_limit(MOST_MEMORY)?;
        let globals = lua.globals();
        let names: Vec<Value> = globals
            .pairs::<Value, Value>()
            .flatten()
            .map(|p| p.0)
            .collect();
        for name in names {
            if !name
                .as_string()
                .is_some_and(|n| SAFE.iter().any(|s| n == *s))
            {
                globals.raw_set(name, Value::Nil)?;
            }
        }
        settings::add(&lua, &reader)?;
        map::install(&lua, run.clone())?;
        // The same numbers every time, so what you saw is what you get.
        let math: mlua::Table = globals.get("math")?;
        math.get::<Function>("randomseed")?.call::<()>(1)?;
        lua.sandbox(true)?;
        let begun = Instant::now();
        let falling = run.map(|r| r.borrow().falling.clone()).unwrap_or_default();
        lua.set_interrupt(move |_| {
            if begun.elapsed() > LONGEST + falling.get() {
                return Err(Error::runtime(
                    "This takes too long. Is there a loop that never ends?",
                ));
            }
            Ok(VmState::Continue)
        });
        lua.load(code)
            .set_name("=script")
            .set_mode(mlua::chunk::ChunkMode::Text)
            .exec()?;
        let build: Value = lua.globals().get("build")?;
        let Value::Function(build) = build else {
            return Err(Error::runtime(
                "A script needs a function called build. That is where it makes things.",
            ));
        };
        Ok((lua, build))
    };
    let (lua, build) = begin().map_err(|e| problem(&e))?;
    let tool = reader.borrow_mut().finish();
    Ok((lua, tool, build))
}

/// Finds the line and the plain words in an error from Lua.
fn problem(e: &Error) -> Problem {
    fn line(text: &str) -> Option<(u32, &str)> {
        let rest = &text[text.find("script:")? + 7..];
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        Some((
            rest[..end].parse().ok()?,
            rest[end..].trim_start_matches(':').trim(),
        ))
    }
    let first = |text: &str| {
        text.split("\nstack traceback")
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };
    match e {
        Error::CallbackError { traceback, cause } => {
            let inner = problem(cause);
            Problem {
                line: inner.line.or(line(traceback).map(|l| l.0)),
                text: inner.text,
            }
        }
        Error::MemoryError(_) => Problem {
            line: None,
            text: "This needs too much memory.".into(),
        },
        Error::RuntimeError(text) | Error::SyntaxError { message: text, .. } => {
            let text = first(text);
            match line(&text) {
                Some((line, rest)) if text.starts_with("script:") => Problem {
                    line: Some(line),
                    text: rest.into(),
                },
                _ => Problem { line: None, text },
            }
        }
        e => Problem {
            line: None,
            text: first(&e.to_string()),
        },
    }
}

/// Counts for the result, and what to select.
fn outcome(batch: Batch, made: Vec<u32>, log: Vec<String>) -> Outcome {
    let mut applied = batch.finish();
    let mine: std::collections::HashSet<u32> = made.iter().copied().collect();
    let (mut brushes, mut entities) = (0, 0);
    let mut tops = Vec::new();
    let mut inside = std::collections::HashSet::new();
    for key in &made {
        let Some(b) = applied.map.find(*key) else {
            continue;
        };
        let solid = b.name().eq_ignore_ascii_case("solid");
        // Brushes made into an entity count as brushes.
        match () {
            _ if solid => brushes += 1,
            _ if b.blocks("solid").next().is_none() => entities += 1,
            _ => {}
        }
        if !solid || map::entity_of(&applied.map, *key).is_none() {
            tops.push(*key);
        }
        inside.extend(b.blocks("solid").map(vmf::Block::key));
    }
    let old = |k: &&u32| !mine.contains(k) && !inside.contains(k);
    let gone = applied
        .removed
        .iter()
        .filter(old)
        .filter(|k| applied.map.find(**k).is_none());
    let changed = applied.changed.iter().filter(old).count() + gone.count();
    applied.select = (!tops.is_empty()).then_some(tops);
    Outcome {
        applied,
        log,
        brushes,
        entities,
        changed,
    }
}
