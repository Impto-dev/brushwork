//! Problems we can see before compiling. The compilers stay silent about most of these.

use scene::{Item, Kind, Scene};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use vmf::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// The map can't be played like this.
    Stop,
    /// It works, but something will be missing or wrong.
    Warn,
}

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub level: Level,
    pub title: String,
    /// Why it happens and what to do.
    pub help: String,
    /// What to select in the map.
    pub keys: Vec<u32>,
    /// Kind of entity that would solve it.
    pub add: Option<&'static str>,
    pub leak: bool,
    /// It has too many corner points. [`crate::fit`] can help.
    pub corners: bool,
}

impl Problem {
    pub fn new(level: Level, title: impl Into<String>, help: &str) -> Problem {
        Problem {
            level,
            title: title.into(),
            help: help.into(),
            keys: Vec::new(),
            add: None,
            leak: false,
            corners: false,
        }
    }

    pub fn at(mut self, keys: Vec<u32>) -> Problem {
        self.keys = keys;
        self
    }

    fn adding(mut self, class: &'static str) -> Problem {
        self.add = Some(class);
        self
    }
}

fn is_start(i: &Item) -> bool {
    let c = i.label.to_lowercase();
    // Game modes use the starts of other Source games too.
    c.starts_with("info_player_") || c == "gmod_player_start"
}

pub fn before(scene: &Scene, map: &Document, solid: &HashSet<String>, lit: bool) -> Vec<Problem> {
    let shown = || scene.items.iter().filter(|i| !i.hidden);
    let keys = |which: &dyn Fn(&Item) -> bool| -> Vec<u32> {
        shown().filter(|i| which(i)).map(|i| i.key).collect()
    };
    let mut out = Vec::new();
    if !shown().any(|i| i.kind == Kind::Brush) {
        out.push(Problem::new(
            Level::Stop,
            "The map is empty",
            "Draw a block first, then turn it into a room.",
        ));
        return out;
    }
    let broken = keys(&|i| i.broken);
    if !broken.is_empty() {
        out.push(
            Problem::new(
                Level::Warn,
                count(broken.len(), "brush is", "brushes are") + " not a closed shape",
                "The compiler may drop it, which can leave a hole. Delete it and draw it again.",
            )
            .at(broken),
        );
    }
    let starts: Vec<&Item> = shown().filter(|i| is_start(i)).collect();
    if starts.is_empty() {
        out.push(
            Problem::new(
                Level::Warn,
                "There is no player start",
                "Players appear in the middle of the map, which may be inside a wall. Put one on the floor.",
            )
            .adding("info_player_start"),
        );
    }
    // Knee height, so a start that touches the floor is fine.
    let stuck = starts.iter().filter(|s| {
        let p = s.origin.unwrap_or_default();
        inside_any(map, [p[0], p[1], p[2] + 24.0])
    });
    let stuck: Vec<u32> = stuck.map(|s| s.key).collect();
    if !stuck.is_empty() {
        out.push(
            Problem::new(
                Level::Warn,
                "A player start is inside a brush",
                "Players would be stuck there. Move it into the open.",
            )
            .at(stuck),
        );
    }
    if !lit {
        out.push(
            Problem::new(
                Level::Warn,
                "There are no lights",
                "Everything is shown at full brightness, without shadows. Add a light to see how the map will look.",
            )
            .adding("light"),
        );
    }
    let parents: HashSet<usize> = scene.items.iter().filter_map(|i| i.parent).collect();
    let places = scene.items.iter().enumerate();
    let mut without: Vec<(&str, u32)> = places
        .filter(|(n, i)| {
            let needs = solid.contains(&i.label.to_lowercase()) && !i.hidden;
            i.kind == Kind::Entity && needs && i.model.is_empty() && !parents.contains(n)
        })
        .filter(|(_, i)| {
            !i.values
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("model"))
        })
        .map(|(_, i)| (i.label.as_str(), i.key))
        .collect();
    without.sort_unstable();
    for group in without.chunk_by(|a, b| a.0 == b.0) {
        out.push(
            Problem::new(
                Level::Warn,
                format!("{} has no brushes", group[0].0),
                "This kind is made from brushes, so it does nothing now. Delete it, select brushes and choose the kind again.",
            )
            .at(group.iter().map(|g| g.1).collect()),
        );
    }
    out.extend(lost_links(scene));
    out
}

/// Links to a name nothing in the map has, such as a typing mistake.
fn lost_links(scene: &Scene) -> Option<Problem> {
    let items = || scene.items.iter().filter(|i| i.kind == Kind::Entity);
    // Copies of other maps bring names we don't know.
    if items().any(|i| i.label.eq_ignore_ascii_case("func_instance")) {
        return None;
    }
    // The game also takes a kind of thing for a name.
    let names: HashSet<String> = items()
        .flat_map(|i| [i.name.to_lowercase(), i.label.to_lowercase()])
        .collect();
    let mut keys = Vec::new();
    let mut lost = Vec::new();
    for i in items() {
        for (_, text) in &i.outputs {
            let to = text.split([',', '\x1b']).next().unwrap_or_default().trim();
            let name = to.to_lowercase();
            let known = match name.strip_suffix('*') {
                Some(start) => names.iter().any(|n| n.starts_with(start)),
                None => names.contains(&name),
            };
            if name.is_empty() || name.starts_with('!') || known {
                continue;
            }
            if keys.last() != Some(&i.key) {
                keys.push(i.key);
            }
            if !lost.contains(&to) {
                lost.push(to);
            }
        }
    }
    if lost.is_empty() {
        return None;
    }
    let list = lost.iter().take(5).copied().collect::<Vec<_>>().join(", ");
    let more = lost.len().saturating_sub(5);
    let list = if more > 0 {
        format!("{list} and {more} more")
    } else {
        list
    };
    Some(
        Problem::new(
            Level::Warn,
            format!("Nothing in the map is called {list}"),
            "A button, door or something else wants to set it off, and then nothing happens. Check the name, or give the right thing that name.",
        )
        .at(keys),
    )
}

pub fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// Whether a point is inside a solid brush of the world.
fn inside_any(map: &Document, p: [f64; 3]) -> bool {
    let solids = map.blocks("world").flat_map(|w| w.blocks("solid"));
    solids.into_iter().any(|s| {
        let sides = scene::brush::sides(s);
        let see_through = |m: &str| {
            let m = m.to_lowercase();
            m.contains("trigger")
                || m.contains("clip")
                || m.contains("water")
                || m.contains("skip")
                || m.contains("hint")
                || m.contains("areaportal")
        };
        sides.len() >= 4
            && !sides
                .iter()
                .any(|(b, s)| see_through(&s.material) || b.blocks("dispinfo").next().is_some())
            && sides.iter().all(|(_, s)| {
                let Some(c) = s.corners.first() else {
                    return false;
                };
                (0..3).map(|n| (p[n] - c[n]) * s.normal[n]).sum::<f64>() < -0.1
            })
    })
}

/// Lights are entities, or textures that the game's `lights.rad` file lists.
pub fn is_lit(scene: &Scene, gmod: &Path) -> bool {
    let shown = || scene.items.iter().filter(|i| !i.hidden);
    if shown().any(|i| i.kind == Kind::Entity && i.label.to_lowercase().starts_with("light")) {
        return true;
    }
    let glow = fs::read(gmod.join("garrysmod/lights.rad")).unwrap_or_default();
    let glow = String::from_utf8_lossy(&glow)
        .to_lowercase()
        .replace('\\', "/");
    let glow: HashSet<&str> = glow
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    let used = |m: &usize| glow.contains(scene.materials[*m].to_lowercase().as_str());
    shown().any(|i| i.materials.iter().any(used))
}
