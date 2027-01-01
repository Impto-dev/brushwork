//! Props that come to rest, with their shapes from the game's own files.

use content::{model::Model, solid::Solid, Content};
use edit::Step;
use fall::{Ask, Fall, Way};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use vmf::Document;

#[derive(Clone)]
struct Known {
    solid: Option<Arc<Solid>>,
    still: bool,
    moves: bool,
}

/// What is known about the models that were looked at.
#[derive(Default)]
pub struct Shapes(Mutex<HashMap<String, Option<Known>>>);

impl Shapes {
    /// Forgets everything, such as when addons have arrived.
    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// The parts a prop is made of for the game. None when it has no shape.
    pub fn parts(&self, content: &RwLock<Content>, path: &str) -> Vec<Vec<[f32; 3]>> {
        let known = self.get(content, path).and_then(|k| k.solid);
        known.map(|s| s.parts.clone()).unwrap_or_default()
    }

    fn get(&self, content: &RwLock<Content>, path: &str) -> Option<Known> {
        let mut known = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let read = || {
            let content = content.read().unwrap_or_else(|e| e.into_inner());
            let m = Model::load(&content, path, 0)?;
            Some(Known {
                solid: Solid::load(&content, path, &m).map(Arc::new),
                still: m.still,
                moves: m.moves,
            })
        };
        known.entry(path.into()).or_insert_with(read).clone()
    }
}

/// A fall, and what each prop has to become in the map. Nothing when it is right already.
pub struct Dropped {
    pub fall: Fall,
    pub stays: Vec<Option<&'static str>>,
    pub pushed: Vec<Option<&'static str>>,
    /// How many can never be pushed.
    pub heavy: usize,
}

impl Dropped {
    /// What to change in the map to keep how they lie at the end.
    pub fn steps(&self, pushed: bool) -> Vec<Step> {
        let mut steps = self.fall.steps();
        let classes = if pushed { &self.pushed } else { &self.stays };
        for (step, class) in steps.iter_mut().zip(classes) {
            step.class = class.map(String::from);
        }
        steps
    }
}

pub fn rest(
    map: &Document,
    content: &RwLock<Content>,
    shapes: &Shapes,
    keys: &[u32],
    way: Way,
    lean: bool,
) -> (Vec<Step>, usize) {
    let solid = |path: &str| shapes.get(content, path)?.solid;
    fall::rest(map, &solid, keys, way, lean)
}

pub fn drop(
    map: &Document,
    content: &RwLock<Content>,
    shapes: &Shapes,
    ask: &Ask,
    stop: &dyn Fn() -> bool,
) -> Result<Dropped, String> {
    let solid = |path: &str| shapes.get(content, path)?.solid;
    let fall = fall::fall(map, &solid, ask, stop)?;
    let mut heavy = 0;
    let mut classes = |push: bool| -> Vec<Option<&'static str>> {
        let one = |key: &u32| {
            let b = map.find(*key)?;
            // Only what was dropped becomes something else.
            let model = ask.keys.contains(key).then(|| b.get("model"))??;
            let known = shapes.get(content, &model)?;
            heavy += usize::from(push && !known.moves);
            let named = b.get("targetname").is_some_and(|n| !n.is_empty());
            let used = named || b.blocks("connections").next().is_some();
            let now = b.get("classname").unwrap_or_default();
            fall::class(&now, known.still, known.moves, used, push)
        };
        fall.keys.iter().map(one).collect()
    };
    let (stays, pushed) = (classes(false), classes(true));
    Ok(Dropped {
        fall,
        stays,
        pushed,
        heavy,
    })
}
