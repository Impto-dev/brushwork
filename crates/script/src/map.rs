//! What a script can do to a map. Each function is one of the editor's own commands.

use crate::{Call, Game, Model, Outcome, Settle, Shared, Toward};
use edit::{Batch, Command, FaceId, Form, How, Land, Path, Stroke, Way};
use mlua::{
    Error, FromLua, FromLuaMulti, Function, IntoLuaMulti, Lua, MultiValue, Result, Table, UserData,
    Value, Variadic, Vector,
};
use scene::math::*;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use vmf::{Block, Document};

/// More than this at once is a mistake far more often than a plan.
const MOST: usize = 5000;
const MOST_LINES: usize = 200;

/// Something in the map: a block, a brush entity, or a light, prop and so on.
#[derive(Clone, Copy)]
pub struct Thing(u32);

pub struct Run {
    batch: Option<Batch>,
    /// Everything this run made, in order.
    made: Vec<u32>,
    selected: Vec<u32>,
    log: Vec<String>,
    material: String,
    game: Game,
    known: HashMap<String, Option<Model>>,
    ground: Option<Vec<[Vec3; 3]>>,
    count: usize,
    /// Time spent on falling things. That is not the script's fault.
    pub falling: Rc<Cell<Duration>>,
    /// Whether `build` is running. Before that a script may only describe itself.
    pub open: bool,
    pub broken: Option<String>,
}

fn fail<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::runtime(text.into()))
}

/// The entity that holds this brush, if it is not part of the world.
pub fn entity_of(map: &Document, key: u32) -> Option<u32> {
    let owner = map.owner(key)?;
    let b = map.find(owner)?;
    b.name().eq_ignore_ascii_case("entity").then_some(owner)
}

impl Run {
    pub fn new(map: &Document, call: &Call, game: Game) -> Run {
        Run {
            batch: Some(Batch::new(map)),
            made: Vec::new(),
            selected: call
                .keys
                .iter()
                .copied()
                .filter(|k| map.find(*k).is_some())
                .collect(),
            log: Vec::new(),
            material: call.material.clone(),
            game,
            known: HashMap::new(),
            ground: None,
            count: 0,
            falling: Rc::default(),
            open: false,
            broken: None,
        }
    }

    pub fn finish(&mut self) -> Outcome {
        self.open = false;
        let batch = self.batch.take().expect("a run finishes once");
        crate::outcome(
            batch,
            std::mem::take(&mut self.made),
            std::mem::take(&mut self.log),
        )
    }

    fn map(&self) -> Result<&Document> {
        match &self.batch {
            Some(b) if self.open => Ok(b.map()),
            _ => fail("Use map inside the build function."),
        }
    }

    fn run(&mut self, command: Command) -> Result<Vec<u32>> {
        self.map()?;
        if let Some(text) = &self.broken {
            return fail(text.clone());
        }
        self.count += 1;
        let done = if self.count > MOST {
            Err(format!("This makes more than {MOST} changes at once."))
        } else {
            self.batch.as_mut().expect("checked above").run(&command)
        };
        done.or_else(|text| {
            self.broken = Some(text.clone());
            fail(text)
        })
    }

    /// Changes to the ground, so what comes next can stand on it.
    fn shape(&mut self, command: Command) -> Result<Vec<u32>> {
        self.ground = None;
        self.run(command)
    }

    /// Gives back how many had nothing to land on.
    fn settle(&mut self, keys: &[u32], how: Settle) -> Result<usize> {
        let keys = self.whole(keys)?;
        let start = Instant::now();
        let settle = self.game.settle.clone();
        let done = settle(self.map()?, &keys, &how);
        self.falling.set(self.falling.get() + start.elapsed());
        let (list, lost) = done.map_err(Error::runtime)?;
        self.run(Command::Each { list })?;
        Ok(lost)
    }

    fn make(&mut self, command: Command) -> Result<Vec<u32>> {
        let mut keys = self.run(command)?;
        // Numbers go up, so this is the order they were made in.
        keys.sort_unstable();
        self.made.extend(&keys);
        Ok(keys)
    }

    /// Whole things: a brush inside an entity stands for that entity.
    fn whole(&self, keys: &[u32]) -> Result<Vec<u32>> {
        let map = self.map()?;
        let mut seen = HashSet::new();
        let here = keys.iter().filter(|k| map.find(**k).is_some());
        let whole = here.map(|k| entity_of(map, *k).unwrap_or(*k));
        Ok(whole.filter(|k| seen.insert(*k)).collect())
    }

    /// Everything in the map that can be picked.
    fn all(&self) -> Result<Vec<u32>> {
        let map = self.map()?;
        let world = map.blocks("world").flat_map(|w| w.blocks("solid"));
        Ok(world.chain(map.blocks("entity")).map(Block::key).collect())
    }

    fn model(&mut self, path: &str) -> Option<Model> {
        let models = self.game.model.clone();
        *self
            .known
            .entry(path.into())
            .or_insert_with(|| models(path))
    }

    /// The highest surface below a point, in the map as it was before the script or after its last
    /// change to terrain.
    fn below(&mut self, at: Vec3) -> Result<Option<Vec3>> {
        if self.ground.is_none() {
            let s = scene::build(self.map()?);
            let point = |i: u32| -> Vec3 {
                let v = &s.vertices[i as usize * 9..];
                [v[0], v[1], v[2]].map(f64::from)
            };
            // The sky and other sides nobody sees are no floor.
            let seen = s.batches.iter().filter(|b| {
                let name = &s.materials[b.material];
                !name.starts_with("tools/") || name.starts_with("tools/toolsblack")
            });
            let all = seen
                .flat_map(|b| s.indices[b.start..b.start + b.count].as_chunks::<3>().0)
                .map(|t| [point(t[0]), point(t[1]), point(t[2])]);
            // Only surfaces that face up can hold something.
            let up = all.filter(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a))[2] > 0.0);
            self.ground = Some(up.collect());
        }
        let mut best: Option<f64> = None;
        for [a, b, c] in self.ground.iter().flatten() {
            let edge = |p: &Vec3, q: &Vec3| {
                (q[0] - p[0]) * (at[1] - p[1]) - (q[1] - p[1]) * (at[0] - p[0])
            };
            let (u, v, w) = (edge(b, c), edge(c, a), edge(a, b));
            let whole = u + v + w;
            if u < 0.0 || v < 0.0 || w < 0.0 || whole <= 0.0 {
                continue;
            }
            let z = (u * a[2] + v * b[2] + w * c[2]) / whole;
            if z <= at[2] + 0.01 && best.is_none_or(|b| z > b) {
                best = Some(z);
            }
        }
        Ok(best.map(|z| [at[0], at[1], z]))
    }

    fn box_of(&self, key: u32) -> Result<(Vec3, Vec3)> {
        let map = self.map()?;
        let Some(b) = map.find(key) else {
            return fail(GONE);
        };
        let own = b.name().eq_ignore_ascii_case("solid").then_some(b);
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for s in own.into_iter().chain(b.blocks("solid")) {
            for c in scene::brush::sides(s).iter().flat_map(|(_, s)| &s.corners) {
                for i in 0..3 {
                    low[i] = low[i].min(c[i]);
                    high[i] = high[i].max(c[i]);
                }
            }
        }
        if low[0] > high[0] {
            let at = b.get("origin").and_then(|o| vec3(&o)).unwrap_or_default();
            return Ok((at, at));
        }
        Ok((low, high))
    }
}

/// How high one dab of the terrain brush goes, for a brush one unit wide at full strength.
const STEP: f64 = edit::DAB;

const GONE: &str = "That thing is not in the map any more.";

pub fn vector(p: Vec3) -> Result<Vector> {
    let [x, y, z] = p.map(|n| n as f32);
    Ok(Vector::new(x, y, z))
}

pub fn things(keys: &[u32]) -> Vec<Thing> {
    keys.iter().map(|k| Thing(*k)).collect()
}

/// A place, as `vec(1, 2, 3)` or `{1, 2, 3}`.
fn place(v: &Value) -> Option<Vec3> {
    let p = match v {
        // Lua keeps places in small numbers, so 0.1 comes back as 0.10000000149.
        Value::Vector(v) => [v.x(), v.y(), v.z()].map(|n| (f64::from(n) * 1e4).round() / 1e4),
        Value::Table(t) if t.raw_len() == 3 => {
            let n = |i: i64| t.get::<f64>(i).ok();
            [n(1)?, n(2)?, n(3)?]
        }
        _ => return None,
    };
    p.iter().all(|n| n.is_finite()).then_some(p)
}

/// Points out misspelled names, which would be ignored otherwise.
pub fn known(t: &Table, what: &str, names: &[&str]) -> Result<()> {
    for pair in t.pairs::<Value, Value>() {
        let (key, _) = pair?;
        let key = key.to_string()?;
        if !names.contains(&key.as_str()) {
            return fail(format!(
                "{what} has no {key}. It knows {}.",
                names.join(", ")
            ));
        }
    }
    Ok(())
}

/// Using a name that does not exist says so.
pub fn strict(lua: &Lua, t: &Table, before: &'static str) -> Result<()> {
    let meta = lua.create_table()?;
    let wrong = move |_: &Lua, (_, key): (Value, String)| -> Result<()> {
        fail(format!("There is no {before}{key}."))
    };
    meta.set("__index", lua.create_function(wrong)?)?;
    t.set_metatable(Some(meta))
}

/// The named values given to one function, such as `map.block { from = a, to = b }`.
struct Given {
    table: Table,
    what: &'static str,
}

impl Given {
    fn read(t: Value, what: &'static str, names: &[&str]) -> Result<Given> {
        let Value::Table(table) = t else {
            return fail(format!(
                "Write {what} {{ ... }} with {} inside.",
                names.join(", ")
            ));
        };
        known(&table, what, names)?;
        Ok(Given { table, what })
    }

    fn maybe(&self, name: &str) -> Result<Option<Vec3>> {
        match self.table.get::<Value>(name)? {
            Value::Nil => Ok(None),
            v => match place(&v) {
                Some(p) => Ok(Some(p)),
                None => fail(format!(
                    "{} needs {name} to be a place, such as vec(0, 0, 64).",
                    self.what
                )),
            },
        }
    }

    fn place(&self, name: &str) -> Result<Vec3> {
        match self.maybe(name)? {
            Some(p) => Ok(p),
            None => fail(format!("{} needs {name}.", self.what)),
        }
    }

    fn number(&self, name: &str, or: Option<f64>) -> Result<f64> {
        match (self.table.get::<Value>(name)?, or) {
            (Value::Nil, Some(n)) => Ok(n),
            (Value::Nil, None) => fail(format!("{} needs {name}.", self.what)),
            (v, _) => match v.as_f64().or(v.as_integer().map(|n| n as f64)) {
                Some(n) if n.is_finite() => Ok(n),
                _ => fail(format!("{} needs {name} to be a number.", self.what)),
            },
        }
    }

    fn tick(&self, name: &str, or: bool) -> Result<bool> {
        match self.table.get::<Value>(name)? {
            Value::Nil => Ok(or),
            Value::Boolean(b) => Ok(b),
            _ => fail(format!("{} needs {name} to be true or false.", self.what)),
        }
    }

    /// One place or a list of them.
    fn places(&self, name: &str) -> Result<Vec<Vec3>> {
        let v = self.table.get::<Value>(name)?;
        if let Some(p) = place(&v) {
            return Ok(vec![p]);
        }
        let Value::Table(list) = v else {
            return fail(format!(
                "{} needs {name}: a place or a list of places.",
                self.what
            ));
        };
        let mut out = Vec::new();
        for (i, v) in list.sequence_values::<Value>().enumerate() {
            match place(&v?) {
                Some(p) => out.push(p),
                None => {
                    return fail(format!(
                        "Place {} in {name} of {} is not a place.",
                        i + 1,
                        self.what
                    ))
                }
            }
        }
        Ok(out)
    }

    fn text(&self, name: &str) -> Result<Option<String>> {
        match self.table.get::<Value>(name)? {
            Value::Nil | Value::Boolean(false) => Ok(None),
            Value::String(s) => Ok(Some(s.to_string_lossy()).filter(|s| !s.is_empty())),
            _ => fail(format!("{} needs {name} to be text in quotes.", self.what)),
        }
    }
}

/// One thing, or a list of them.
fn keys(v: &Value) -> Result<Vec<u32>> {
    match v {
        Value::UserData(u) => Ok(vec![u.borrow::<Thing>()?.0]),
        Value::Table(t) => {
            let mut out = Vec::new();
            for v in t.sequence_values::<Value>() {
                out.extend(keys(&v?)?);
            }
            Ok(out)
        }
        _ => fail("This needs something from the map, such as what map.block gives back."),
    }
}

impl FromLua for Thing {
    fn from_lua(v: Value, _: &Lua) -> Result<Self> {
        match v {
            Value::UserData(u) => Ok(*u.borrow::<Thing>()?),
            _ => fail("This needs one thing from the map."),
        }
    }
}

impl UserData for Thing {
    fn add_methods<M: mlua::UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method("__eq", |_, this, other: Thing| Ok(this.0 == other.0));
        m.add_meta_method("__tostring", |lua, this, ()| {
            let run = shared(lua)?;
            let run = run.borrow();
            Ok(match run.map()?.find(this.0) {
                Some(b) => b.get("classname").unwrap_or("block".into()),
                None => "something that is gone".into(),
            })
        });
        m.add_meta_method("__index", |lua, this, key: String| {
            let run = shared(lua)?;
            let run = run.borrow();
            let Some(b) = run.map()?.find(this.0) else {
                return fail(GONE);
            };
            let text = |t: Option<String>| match t {
                Some(t) => lua.create_string(t).map(Value::String),
                None => Ok(Value::Nil),
            };
            let solid = b.name().eq_ignore_ascii_case("solid");
            let first = if solid { Some(b) } else { b.blocks("solid").next() };
            match key.as_str() {
                "class" => text(b.get("classname").or(Some("block".into()))),
                "name" => text(b.get("targetname")),
                "model" => text(b.get("model")),
                "texture" => text(first.and_then(|s| s.blocks("side").next()?.get("material"))),
                "low" | "high" | "size" | "middle" | "at" => {
                    let (low, high) = run.box_of(this.0)?;
                    let origin = b.get("origin").and_then(|o| vec3(&o));
                    Ok(Value::Vector(vector(match key.as_str() {
                        "low" => low,
                        "high" => high,
                        "size" => sub(high, low),
                        "at" if origin.is_some() => origin.unwrap_or_default(),
                        _ => mul(add(low, high), 0.5),
                    })?))
                }
                "get" => {
                    let get = |lua: &Lua, (this, key): (Thing, String)| {
                        let run = shared(lua)?;
                        let run = run.borrow();
                        Ok(run.map()?.find(this.0).and_then(|b| b.get(&key)))
                    };
                    lua.create_function(get).map(Value::Function)
                }
                _ => fail(format!(
                    "A thing has no {key}. It knows class, name, model, texture, low, high, size, middle, at and get."
                )),
            }
        });
    }
}

fn shared(lua: &Lua) -> Result<Shared> {
    match lua.app_data_ref::<Shared>() {
        Some(run) => Ok(run.clone()),
        None => fail("Use map inside the build function."),
    }
}

/// Everything a hole goes through when nothing is named: walls and details, but no doors or triggers.
fn walls(map: &Document) -> Vec<u32> {
    let detail = map.blocks("entity").filter(|e| {
        e.get("classname")
            .is_some_and(|c| c.eq_ignore_ascii_case("func_detail"))
    });
    let world = map.blocks("world").flat_map(|w| w.blocks("solid"));
    world.chain(detail).map(Block::key).collect()
}

/// The sides of these things that face one way, or all of them.
fn facing(map: &Document, keys: &[u32], side: Option<&str>) -> Result<Vec<FaceId>> {
    let fits = |n: Vec3| match side {
        None => true,
        Some("top") => n[2] > 0.7,
        Some("bottom") => n[2] < -0.7,
        Some("sides") => n[2].abs() <= 0.7,
        Some("x") => n[0] > 0.7,
        Some("-x") => n[0] < -0.7,
        Some("y") => n[1] > 0.7,
        Some("-y") => n[1] < -0.7,
        _ => false,
    };
    if side.is_some_and(|s| !["top", "bottom", "sides", "x", "-x", "y", "-y"].contains(&s)) {
        return fail("The side is top, bottom, sides, x, -x, y or -y.");
    }
    let mut out = Vec::new();
    for key in keys {
        let Some(b) = map.find(*key) else {
            return fail(GONE);
        };
        let own = b.name().eq_ignore_ascii_case("solid").then_some(b);
        for s in own.into_iter().chain(b.blocks("solid")) {
            let all = scene::brush::sides(s).into_iter().enumerate();
            let mine = all.filter(|(_, (_, s))| fits(s.normal));
            out.extend(mine.map(|(side, _)| FaceId { key: s.key(), side }));
        }
    }
    Ok(out)
}

/// The far side of a circle, with 0 degrees along X.
fn round(at: Vec3, degrees: f64, radius: f64) -> Vec3 {
    let a = degrees.to_radians();
    add(at, [a.cos() * radius, a.sin() * radius, 0.0])
}

pub fn add_all(points: &[Vec3], by: Vec3) -> Vec<Vec3> {
    let far = points.iter().map(|p| add(*p, by));
    points.iter().copied().chain(far).collect()
}

/// A function that says so when it is given more than it uses, such as a filter for `map.all`.
fn counted<A: FromLuaMulti, R: IntoLuaMulti>(
    lua: &Lua,
    name: &'static str,
    f: impl Fn(&Lua, A) -> Result<R> + 'static,
) -> Result<Function> {
    let most = match name {
        "made" | "selected" | "all" => 0,
        "move" | "copy" | "set" | "tie" | "drop" => 2,
        "fit" | "rest" | "paint" | "swap" | "turn" => 3,
        _ => 1,
    };
    lua.create_function(move |lua, given: MultiValue| {
        if given.len() > most {
            return match (name, most) {
                ("all", _) => {
                    fail("map.all takes nothing. To pick some, use map.find(\"light\") or a loop.")
                }
                (_, 0) => fail(format!("map.{name} takes nothing.")),
                _ => fail(format!(
                    "map.{name} takes at most {most}, not {}.",
                    given.len()
                )),
            };
        }
        f(lua, A::from_lua_multi(given, lua)?)
    })
}

pub fn install(lua: &Lua, run: Option<Shared>) -> Result<()> {
    if let Some(run) = &run {
        lua.set_app_data(run.clone());
    }
    let globals = lua.globals();
    let make_vec = |_: &Lua, (x, y, z): (f64, f64, Option<f64>)| vector([x, y, z.unwrap_or(0.0)]);
    globals.set("vec", lua.create_function(make_vec)?)?;
    globals.set("up", vector([0.0, 0.0, 1.0])?)?;
    globals.set(
        "way",
        lua.create_function(|_, degrees: f64| vector(round([0.0; 3], degrees, 1.0)))?,
    )?;
    globals.set(
        "print",
        lua.create_function(|lua, all: Variadic<Value>| {
            let words = all
                .iter()
                .map(|v| v.to_string())
                .collect::<Result<Vec<_>>>()?;
            // While a script only describes itself, nobody is reading.
            if let Ok(run) = shared(lua) {
                let log = &mut run.borrow_mut().log;
                if log.len() < MOST_LINES {
                    log.push(words.join("  ").chars().take(500).collect());
                }
            }
            Ok(())
        })?,
    )?;

    let map = lua.create_table()?;
    /// Adds one function to `map`.
    macro_rules! give {
        ($name:literal, $f:expr) => {
            map.set($name, counted(lua, $name, $f)?)?;
        };
    }
    give!("block", |lua, t: Value| {
        let g = Given::read(t, "map.block", &["from", "to", "texture"])?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let material = g.text("texture")?.unwrap_or(run.material.clone());
        let (low, high) = (g.place("from")?, g.place("to")?);
        one(run.make(Command::AddBlock {
            low,
            high,
            material,
        })?)
    });
    give!("shape", |lua, t: Value| {
        let g = Given::read(t, "map.shape", &["points", "by", "texture"])?;
        let mut points = Vec::new();
        for (i, p) in g
            .table
            .get::<Vec<Value>>("points")
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            match place(p) {
                Some(p) => points.push(p),
                None => return fail(format!("Point {} of map.shape is not a place.", i + 1)),
            }
        }
        if points.len() < 3 {
            return fail("map.shape needs points: a list of places.");
        }
        if let Some(by) = g.maybe("by")? {
            points = add_all(&points, by);
        }
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let material = g.text("texture")?.unwrap_or(run.material.clone());
        one(run.make(Command::AddShape { points, material })?)
    });
    give!("wedge", |lua, t: Value| {
        const KNOWN: [&str; 7] = ["at", "from", "to", "radius", "inner", "tall", "texture"];
        let g = Given::read(t, "map.wedge", &KNOWN)?;
        let (at, from, to) = (
            g.place("at")?,
            g.number("from", None)?,
            g.number("to", None)?,
        );
        let (radius, inner) = (g.number("radius", None)?, g.number("inner", Some(0.0))?);
        let tall = g.number("tall", None)?;
        if (to - from).abs() > 120.0 {
            return fail("One map.wedge can be 120 degrees wide at most. Use more of them.");
        }
        if inner < 0.0 || inner >= radius {
            return fail("map.wedge needs a radius that is bigger than inner.");
        }
        let mut points = vec![round(at, from, radius), round(at, to, radius)];
        if inner > 0.0 {
            points.extend([round(at, from, inner), round(at, to, inner)]);
        } else {
            points.push(at);
        }
        let points = add_all(&points, [0.0, 0.0, tall]);
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let material = g.text("texture")?.unwrap_or(run.material.clone());
        one(run.make(Command::AddShape { points, material })?)
    });
    give!("pillar", |lua, t: Value| {
        let g = Given::read(
            t,
            "map.pillar",
            &["at", "radius", "tall", "sides", "texture"],
        )?;
        let (at, radius) = (g.place("at")?, g.number("radius", None)?);
        let (tall, sides) = (g.number("tall", None)?, g.number("sides", Some(12.0))?);
        if !(3.0..=32.0).contains(&sides) || sides.fract() != 0.0 {
            return fail("map.pillar can have 3 to 32 sides.");
        }
        let turn = 360.0 / sides;
        let corner = |i: usize| round(at, turn * (i as f64 + 0.5), radius);
        let points: Vec<Vec3> = (0..sides as usize).map(corner).collect();
        let points = add_all(&points, [0.0, 0.0, tall]);
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let material = g.text("texture")?.unwrap_or(run.material.clone());
        one(run.make(Command::AddShape { points, material })?)
    });
    give!("room", |lua, t: Value| {
        let g = Given::read(t, "map.room", &["from", "to", "wall", "texture"])?;
        let (low, high) = (g.place("from")?, g.place("to")?);
        let wall = g.number("wall", Some(16.0))?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let material = g.text("texture")?.unwrap_or(run.material.clone());
        Ok(things(&run.make(Command::Room {
            low,
            high,
            wall,
            material,
        })?))
    });
    for name in ["stairs", "ramp"] {
        let climb = move |lua: &Lua, t: Value| {
            let what = if name == "ramp" {
                "map.ramp"
            } else {
                "map.stairs"
            };
            let g = Given::read(t, what, &["from", "to", "up", "texture"])?;
            let (low, high) = (g.place("from")?, g.place("to")?);
            let up = match g.text("up")?.as_deref() {
                None | Some("x") => Way {
                    axis: 0,
                    back: false,
                },
                Some("-x") => Way {
                    axis: 0,
                    back: true,
                },
                Some("y") => Way {
                    axis: 1,
                    back: false,
                },
                Some("-y") => Way {
                    axis: 1,
                    back: true,
                },
                _ => {
                    return fail(format!(
                        "{what} climbs towards \"x\", \"-x\", \"y\" or \"-y\"."
                    ))
                }
            };
            let run = shared(lua)?;
            let mut run = run.borrow_mut();
            let material = g.text("texture")?.unwrap_or(run.material.clone());
            one(run.make(if name == "ramp" {
                Command::Ramp {
                    low,
                    high,
                    up,
                    material,
                }
            } else {
                Command::Stairs {
                    low,
                    high,
                    up,
                    material,
                }
            })?)
        };
        map.set(name, lua.create_function(climb)?)?;
    }
    give!("entity", |lua, t: Value| {
        let g = Given::read(t, "map.entity", &["class", "at", "turn", "values"])?;
        let Some(class) = g.text("class")? else {
            return fail("map.entity needs class, such as \"light\".");
        };
        let mut values = Vec::new();
        if let Some(turn) = g.table.get::<Option<Value>>("turn")? {
            values.push(("angles".into(), angles(&turn)?));
        }
        values.extend(pairs(g.table.get("values")?)?);
        let command = Command::AddEntity {
            class,
            origin: g.place("at")?,
            values,
        };
        one(shared(lua)?.borrow_mut().make(command)?)
    });
    give!("prop", |lua, t: Value| {
        let g = Given::read(t, "map.prop", &["model", "at", "turn", "pushed", "values"])?;
        let Some(model) = g.text("model")? else {
            return fail("map.prop needs a model. Pick one first.");
        };
        let model = model.replace('\\', "/").to_lowercase();
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let facts = run.model(&model);
        let pushed = g.table.get::<Option<bool>>("pushed")?.unwrap_or(false);
        let class = match facts {
            Some(m) if pushed && m.moves => "prop_physics",
            Some(m) if m.still => "prop_static",
            _ => "prop_dynamic_override",
        };
        let turn = g.table.get::<Option<Value>>("turn")?;
        let mut values = vec![("model".into(), model)];
        values.push((
            "angles".into(),
            turn.map_or(Ok("0 0 0".into()), |t| angles(&t))?,
        ));
        values.push(("skin".into(), "0".into()));
        values.push(("solid".into(), "6".into()));
        values.extend(pairs(g.table.get("values")?)?);
        // It stands on the spot, wherever its own middle is.
        let origin = add(g.place("at")?, [0.0, 0.0, -facts.map_or(0.0, |m| m.low)]);
        one(run.make(Command::AddEntity {
            class: class.into(),
            origin,
            values,
        })?)
    });

    // Terrain
    give!("land", |lua, t: Value| {
        const KNOWN: [&str; 10] = [
            "at", "shape", "width", "height", "rough", "seed", "edges", "steep", "ready", "texture",
        ];
        let g = Given::read(t, "map.land", &KNOWN)?;
        let form = match g.text("shape")?.as_deref() {
            Some("flat") => Form::Flat,
            None | Some("hills") => Form::Hills,
            Some("peaks") => Form::Peaks,
            Some("valley") => Form::Valley,
            Some("island") => Form::Island,
            Some("crater") => Form::Crater,
            _ => return fail(
                "The shape of map.land is \"flat\", \"hills\", \"peaks\", \"valley\", \"island\" or \"crater\".",
            ),
        };
        let height = if form == Form::Flat { 0.0 } else { 384.0 };
        let land = Land {
            middle: g.maybe("at")?.unwrap_or_default(),
            form,
            width: g.number("width", Some(2048.0))?,
            height: g.number("height", Some(height))?,
            rough: g.number("rough", Some(if form == Form::Flat { 0.0 } else { 0.25 }))?,
            seed: g.number("seed", Some(1.0))?.clamp(0.0, 1e9) as u32,
            edges: g.tick("edges", true)?,
            steep: g.tick("steep", true)?,
            material: g
                .text("texture")?
                .unwrap_or("nature/blendgrassdirt01".into()),
            picture: None,
            ready: g.tick("ready", false)?,
        };
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        run.ground = None;
        Ok(things(&run.make(Command::AddLand(land))?))
    });
    give!("sculpt", |lua, t: Value| {
        const KNOWN: [&str; 6] = ["how", "at", "size", "by", "strength", "edges"];
        let g = Given::read(t, "map.sculpt", &KNOWN)?;
        let how = match g.text("how")?.as_deref() {
            Some("raise") => How::Raise,
            Some("lower") => How::Lower,
            Some("smooth") => How::Smooth,
            Some("flatten") => How::Flatten,
            Some("rough") => How::Rough,
            Some("first") => How::First,
            Some("second") => How::Second,
            _ => return fail("map.sculpt needs how: \"raise\", \"lower\", \"smooth\", \"flatten\", \"rough\", or \"first\" or \"second\" to paint with that texture."),
        };
        let places = g.places("at")?;
        let size = g.number("size", None)?.clamp(8.0, 8192.0);
        let up_down = matches!(how, How::Raise | How::Lower);
        let (times, strength) = if up_down {
            let by = g.number("by", None)?.abs();
            let times = (by / (size * STEP)).ceil().clamp(1.0, 500.0);
            (times, by / (times * size * STEP))
        } else {
            (12.0, g.number("strength", Some(0.7))?)
        };
        let edges = g.tick("edges", false)?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        // Each place on its own, so `by` is right where two of them overlap less than fully.
        let dabs = places.iter().flat_map(|p| vec![*p; times as usize]);
        run.shape(Command::Sculpt(Stroke {
            how,
            dabs: dabs.collect(),
            normal: [0.0, 0.0, 1.0],
            size,
            strength,
            edges,
        }))?;
        Ok(())
    });
    give!("path", |lua, t: Value| {
        const KNOWN: [&str; 6] = ["points", "width", "soft", "dig", "level", "paint"];
        let g = Given::read(t, "map.path", &KNOWN)?;
        let width = g.number("width", Some(96.0))?;
        let path = Path {
            points: g.places("points")?,
            lifts: Vec::new(),
            normal: [0.0, 0.0, 1.0],
            width,
            soft: g.number("soft", Some(128.0))?,
            dig: g.number("dig", Some(0.0))?,
            level: g.tick("level", true)?,
            paint: g.tick("paint", true)?,
        };
        shared(lua)?.borrow_mut().shape(Command::Path(path))?;
        Ok(())
    });
    give!("paint_land", |lua, t: Option<Value>| {
        let t = t.unwrap_or(Value::Table(lua.create_table()?));
        let g = Given::read(t, "map.paint_land", &["land", "steep", "low"])?;
        let keys = match g.table.get::<Value>("land")? {
            Value::Nil => Vec::new(),
            v => keys(&v)?,
        };
        let (steep, low) = (g.tick("steep", true)?, g.tick("low", false)?);
        shared(lua)?
            .borrow_mut()
            .shape(Command::PaintLand { keys, steep, low })?;
        Ok(())
    });
    give!("terrain", |lua, (what, side): (Value, Option<String>)| {
        let keys = keys(&what)?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let faces = facing(run.map()?, &keys, Some(side.as_deref().unwrap_or("top")))?;
        run.shape(Command::Bend { faces })?;
        Ok(())
    });

    // Changing things
    give!("paint", |lua,
                    (what, material, side): (
        Value,
        String,
        Option<String>
    )| {
        let mut keys = keys(&what)?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let mut faces = Vec::new();
        if let Some(side) = side {
            faces = facing(run.map()?, &keys, Some(&side))?;
            keys.clear();
        }
        run.run(Command::Paint {
            faces,
            keys,
            material,
        })?;
        Ok(())
    });
    give!("fit", |lua,
                  (what, side, part): (
        Value,
        Option<String>,
        Option<String>
    )| {
        let keys = keys(&what)?;
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let faces = facing(run.map()?, &keys, side.as_deref())?;
        for face in faces {
            let solid = run.map()?.find(face.key);
            let side = solid.and_then(|s| s.blocks("side").nth(face.side));
            let name = side.and_then(|s| s.get("material")).unwrap_or_default();
            let shown = match &part {
                None => (run.game.texture)(&name)
                    .ok_or_else(|| Error::runtime(format!("The size of {name} is not known.")))?,
                Some(part) => {
                    let all = (run.game.parts)(&name).unwrap_or_default();
                    let found = all.iter().find(|p| p.0.eq_ignore_ascii_case(part));
                    let Some(found) = found else {
                        let names: Vec<_> = all.iter().map(|p| format!("\"{}\"", p.0)).collect();
                        return fail(if names.is_empty() {
                            format!("{name} has no marked parts.")
                        } else {
                            format!(
                                "{name} has no part \"{part}\". It has {}.",
                                names.join(", ")
                            )
                        });
                    };
                    found.1
                }
            };
            run.run(Command::FitTexture {
                faces: vec![face],
                size: shown.size,
                start: shown.start,
                straight: part.is_some(),
            })?;
        }
        Ok(())
    });
    give!("hole", |lua, t: Value| {
        let g = Given::read(t, "map.hole", &["from", "to", "through"])?;
        let (low, high) = (g.place("from")?, g.place("to")?);
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let keys = match g.table.get::<Value>("through")? {
            Value::Nil => walls(run.map()?),
            v => keys(&v)?,
        };
        run.run(Command::CutOut { keys, low, high })?;
        Ok(())
    });
    give!("swap", |lua,
                   (from, to, what): (
        String,
        String,
        Option<Value>
    )| {
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let keys = what.map_or_else(|| run.all(), |v| keys(&v))?;
        let done = run.run(Command::SwapMaterial {
            keys,
            from: from.replace('\\', "/"),
            to,
        })?;
        Ok(run.whole(&done)?.len())
    });
    give!("move", |lua, (what, by): (Value, Value)| {
        let Some(by) = place(&by) else {
            return fail("map.move needs how far, such as vec(0, 0, 64).");
        };
        let m = [
            1.0, 0.0, 0.0, by[0], 0.0, 1.0, 0.0, by[1], 0.0, 0.0, 1.0, by[2],
        ];
        transform(lua, keys(&what)?, m)
    });
    give!("rest", |lua,
                   (what, way, lean): (
        Value,
        Option<String>,
        Option<bool>
    )| {
        let way = match way.as_deref() {
            None | Some("down") => Toward::Down,
            Some("up") => Toward::Up,
            Some("wall") => Toward::Wall,
            _ => return fail("map.rest goes \"down\", \"up\" or to the nearest \"wall\"."),
        };
        let lean = lean.unwrap_or(false);
        let run = shared(lua)?;
        let lost = run
            .borrow_mut()
            .settle(&keys(&what)?, Settle::Rest { way, lean })?;
        Ok(lost)
    });
    give!("drop", |lua, (what, how): (Value, Option<Value>)| {
        let how = how.unwrap_or(Value::Table(lua.create_table()?));
        let g = Given::read(how, "map.drop", &["bounce", "push", "pushed", "again"])?;
        let how = Settle::Drop {
            bounce: g.number("bounce", Some(0.1))? as f32,
            push: g.number("push", Some(0.0))? as f32,
            pushed: g.table.get::<Option<bool>>("pushed")?.unwrap_or(false),
            again: g.number("again", Some(0.0))? as u32,
        };
        let run = shared(lua)?;
        let lost = run.borrow_mut().settle(&keys(&what)?, how)?;
        Ok(lost)
    });
    give!("turn", |lua,
                   (what, degrees, around): (
        Value,
        f64,
        Option<Value>
    )| {
        let keys = keys(&what)?;
        let around = match around {
            Some(v) => match place(&v) {
                Some(p) => p,
                None => return fail("map.turn turns around a place, such as at."),
            },
            None => middle(&shared(lua)?.borrow(), &keys)?,
        };
        let (sin, cos) = degrees.to_radians().sin_cos();
        let [x, y, _] = around;
        let m = [
            cos,
            -sin,
            0.0,
            x - cos * x + sin * y,
            sin,
            cos,
            0.0,
            y - sin * x - cos * y,
            0.0,
            0.0,
            1.0,
            0.0,
        ];
        transform(lua, keys, m)
    });
    give!("copy", |lua, (what, by): (Value, Value)| {
        let Some(by) = place(&by) else {
            return fail("map.copy needs how far away, such as vec(128, 0, 0).");
        };
        let keys = keys(&what)?;
        Ok(things(
            &shared(lua)?
                .borrow_mut()
                .make(Command::Duplicate { keys, by })?,
        ))
    });
    give!("remove", |lua, what: Value| {
        let keys = keys(&what)?;
        shared(lua)?.borrow_mut().run(Command::Delete { keys })?;
        Ok(())
    });
    give!("set", |lua, (what, values): (Value, Table)| {
        let (keys, values) = (keys(&what)?, pairs(Some(values))?);
        shared(lua)?
            .borrow_mut()
            .run(Command::SetValues { keys, values })?;
        Ok(())
    });
    give!("link", |lua, t: Value| {
        const KNOWN: [&str; 7] = ["from", "when", "to", "does", "value", "wait", "times"];
        let g = Given::read(t, "map.link", &KNOWN)?;
        let need = |name: &str| match g.text(name)? {
            Some(t) if !t.trim().is_empty() => Ok(t.trim().to_owned()),
            _ => fail(format!("map.link needs {name}, such as {}.", example(name))),
        };
        let from = keys(&g.table.get("from")?)?;
        let (when, does) = (need("when")?, need("does")?);
        let value = g.text("value")?.unwrap_or_default();
        let wait = g.number("wait", Some(0.0))?;
        let times = g.number("times", Some(-1.0))?;
        if wait < 0.0 || (times < 1.0 && times != -1.0) || times.fract() != 0.0 {
            return fail("map.link: wait is 0 or more seconds, and times is 1 or more. Leave times out for every time.");
        }
        let run = shared(lua)?;
        let mut run = run.borrow_mut();
        let mut list = Vec::new();
        // A link goes by name, so what has none gets one.
        let to = match g.table.get::<Value>("to")? {
            Value::String(name) => vec![name.to_str()?.trim().to_owned()],
            v => {
                let map = run.map()?;
                let named = |b: &Block| b.get("targetname").filter(|n| !n.trim().is_empty());
                let mut taken: HashSet<String> = map
                    .blocks("entity")
                    .filter_map(named)
                    .map(|n| n.to_lowercase())
                    .collect();
                let mut to = Vec::new();
                for key in keys(&v)? {
                    let Some(b) = map.find(key) else {
                        return fail(GONE);
                    };
                    let name = named(b).unwrap_or_else(|| {
                        let class = b.get("classname").unwrap_or_default();
                        let class = class.to_lowercase();
                        // A func_door_rotating is a door.
                        let class = class.strip_suffix("_rotating").unwrap_or(&class);
                        let base = class.rsplit('_').next().unwrap_or("thing").to_owned();
                        let free = (1..).map(|n| format!("{base}_{n}"));
                        let name = free
                            .into_iter()
                            .find(|n| !taken.contains(n))
                            .unwrap_or(base);
                        list.push(edit::Links {
                            key,
                            outputs: None,
                            name: Some(name.clone()),
                        });
                        name
                    });
                    taken.insert(name.to_lowercase());
                    if !to.contains(&name) {
                        to.push(name);
                    }
                }
                to
            }
        };
        if to.iter().any(String::is_empty) || to.is_empty() {
            return fail("map.link needs to: what it sets off, or its name.");
        }
        if [&when, &does, &value]
            .into_iter()
            .chain(&to)
            .any(|t| t.contains([',', '"', '\x1b', '\n']))
        {
            return fail("map.link: a name or value can't have commas or quotes in it.");
        }
        for key in from {
            let Some(b) = run.map()?.find(key) else {
                return fail(GONE);
            };
            let mut outputs: Vec<(String, String)> =
                b.blocks("connections").flat_map(|c| c.pairs()).collect();
            outputs.extend(
                to.iter()
                    .map(|to| (when.clone(), format!("{to},{does},{value},{wait},{times}"))),
            );
            list.push(edit::Links {
                key,
                outputs: Some(outputs),
                name: None,
            });
        }
        run.run(Command::Link { list })?;
        Ok(())
    });
    give!("tie", |lua, (class, what): (String, Option<Value>)| tie(
        lua, class, what
    ));
    give!("detail", |lua, what: Option<Value>| tie(
        lua,
        "func_detail".into(),
        what
    ));
    give!("untie", |lua, what: Value| {
        let keys = keys(&what)?;
        Ok(things(
            &shared(lua)?.borrow_mut().run(Command::Untie { keys })?,
        ))
    });

    // Looking around
    give!("made", |lua, ()| {
        let run = shared(lua)?;
        let run = run.borrow();
        Ok(things(&run.whole(&run.made)?))
    });
    give!("selected", |lua, ()| {
        let run = shared(lua)?;
        let run = run.borrow();
        Ok(things(&run.whole(&run.selected)?))
    });
    give!("all", |lua, ()| Ok(things(&shared(lua)?.borrow().all()?)));
    give!("find", |lua, name: String| {
        let run = shared(lua)?;
        let run = run.borrow();
        let map = run.map()?;
        let fits = |key: &u32| {
            map.find(*key).is_some_and(|b| {
                let same = |v: &str| b.get(v).is_some_and(|v| v.eq_ignore_ascii_case(&name));
                same("classname") || same("targetname")
            })
        };
        let found: Vec<u32> = run.all()?.into_iter().filter(fits).collect();
        Ok(things(&found))
    });
    give!("ground", |lua, at: Value| {
        let Some(at) = place(&at) else {
            return fail("map.ground needs a place, such as vec(0, 0, 64).");
        };
        let found = shared(lua)?.borrow_mut().below(at)?;
        found.map(vector).transpose()
    });
    strict(lua, &map, "map.")?;
    globals.set("map", map)
}

fn one(keys: Vec<u32>) -> Result<Option<Thing>> {
    Ok(keys.first().map(|k| Thing(*k)))
}

/// Degrees around the up axis, or all three angles.
fn angles(v: &Value) -> Result<String> {
    match (v.as_f64().or(v.as_integer().map(|n| n as f64)), place(v)) {
        (Some(n), _) if n.is_finite() => Ok(format!("0 {} 0", (n * 100.0).round() / 100.0)),
        (_, Some([a, b, c])) => Ok(format!("{a} {b} {c}")),
        _ => fail("turn is a number of degrees."),
    }
}

fn pairs(t: Option<Table>) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for pair in t.iter().flat_map(|t| t.pairs::<String, Value>()) {
        let (key, value) = pair?;
        let value = match (&value, place(&value)) {
            (Value::Boolean(b), _) => u8::from(*b).to_string(),
            (_, Some([a, b, c])) => format!("{a} {b} {c}"),
            _ => value.to_string()?,
        };
        out.push((key, value));
    }
    // Lua gives them in any order.
    out.sort();
    Ok(out)
}

fn middle(run: &Run, keys: &[u32]) -> Result<Vec3> {
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for k in keys {
        let (l, h) = run.box_of(*k)?;
        for i in 0..3 {
            low[i] = low[i].min(l[i]);
            high[i] = high[i].max(h[i]);
        }
    }
    Ok(mul(add(low, high), 0.5))
}

fn transform(lua: &Lua, keys: Vec<u32>, matrix: [f64; 12]) -> Result<MultiValue> {
    if !keys.is_empty() {
        let texture_lock = true;
        shared(lua)?.borrow_mut().run(Command::Transform {
            keys,
            matrix,
            texture_lock,
        })?;
    }
    Ok(MultiValue::new())
}

fn example(name: &str) -> &'static str {
    match name {
        "when" => "\"OnPressed\"",
        _ => "\"Open\"",
    }
}

/// Makes blocks into one entity. Without a list it takes every loose block made so far.
fn tie(lua: &Lua, class: String, what: Option<Value>) -> Result<Option<Thing>> {
    let run = shared(lua)?;
    let mut run = run.borrow_mut();
    let keys = match &what {
        Some(v) => keys(v)?,
        None => run.made.clone(),
    };
    let map = run.map()?;
    let solid = |k: &u32| {
        map.find(*k)
            .is_some_and(|b| b.name().eq_ignore_ascii_case("solid"))
    };
    let mut loose = keys;
    loose.retain(|k| solid(k) && (what.is_some() || entity_of(map, *k).is_none()));
    if loose.is_empty() {
        return fail("There are no blocks to turn into an entity.");
    }
    one(run.make(Command::Tie { keys: loose, class })?)
}
