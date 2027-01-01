//! Reads what the compilers write, and says it in plain words.

use crate::check::{Level, Problem};
use scene::{Item, Kind, Scene};

const LEAK: &str = "Something inside can be reached from the empty space around the map. Follow the red line to the gap and close it. If the thing itself is outside or inside a wall, move it into the room.";
const DYNAMIC: &str =
    "This model is made to be moved, so it was left out. Change its kind to prop_physics or prop_dynamic.";

/// What a compiler says about a brush, and what we say.
const BRUSH: &[(&str, &str, &str)] = &[
    (
        "no visible sides",
        "A brush can't be seen",
        "All its sides have tool textures that hide them. Delete it if you don't need it.",
    ),
    (
        "microbrush",
        "A brush is too small",
        "The compiler can't handle tiny brushes. Make it larger or delete it.",
    ),
    (
        "bounds out of range",
        "A brush is too far out",
        "Everything must stay within 16384 units of the middle of the map.",
    ),
    (
        "areaportal",
        "An areaportal is in the wrong place",
        "It has to fill one opening between two rooms completely, touching the walls all around.",
    ),
    (
        "origin brush",
        "An origin brush is loose",
        "It has to be part of an entity that turns, such as a door.",
    ),
    (
        "",
        "The compiler refused a brush",
        "Delete it and draw it again.",
    ),
];

/// The limits of the game, by what the compilers say about them. The first that fits counts.
/// They go before `BRUSH`: some name the brush where the room ran out, which is not to blame.
const LIMITS: &[(&str, Level, &str, &str)] = &[
    (
        "max portal count",
        Level::Stop,
        "Too many small spaces to look through",
        "Small brushes cut the map into thousands of spaces, and the compiler works out what can be seen from each. Turn small brushes into detail. Keep the outer walls as they are.",
    ),
    (
        "too many unique verts",
        Level::Stop,
        "The brushes have too many corners",
        "Many small or round brushes use up the corners a map may have. Use props for detailed things, or remove some. Turning brushes into detail does not help with this.",
    ),
    (
        "too many texinfos",
        Level::Stop,
        "Textures are placed in too many ways",
        "Every other size, angle or shift of a texture counts. Give sides that look alike the same settings.",
    ),
    (
        "too many unique texture",
        Level::Stop,
        "The map has too many different textures",
        "Use the same textures in more places.",
    ),
    (
        "too many brush models",
        Level::Stop,
        "Too many things made of brushes",
        "Every door, trigger and other entity made of brushes counts. Join those that do the same, or turn those that do nothing into detail.",
    ),
    (
        "max_map_entities",
        Level::Stop,
        "The map has too many entities",
        "Remove some, or use static props for things that never move.",
    ),
    (
        "max_map_dispinfo",
        Level::Stop,
        "The map has too many pieces of terrain",
        "Use fewer, larger pieces.",
    ),
    (
        "unique areas",
        Level::Stop,
        "Areaportals split the map into too many parts",
        "Remove the areaportals you need least.",
    ),
    (
        "max_map_portalverts",
        Level::Stop,
        "An areaportal is in the wrong place",
        "It has to fill one opening between two rooms completely, touching the walls all around.",
    ),
    (
        "too many switched lights",
        Level::Stop,
        "Too many lights that can be switched",
        "Lights with the same name count as one. Give lights that switch together the same name, and take the name off lights that always stay on.",
    ),
    (
        "too many light styles on a face",
        Level::Warn,
        "Too many changing lights on one side",
        "Only a few lights that switch or flicker can shine on the same side. Move some away, or give lights that switch together the same name.",
    ),
    (
        "touching too many faces",
        Level::Stop,
        "An overlay covers too many sides",
        "Make it smaller, or use several.",
    ),
    (
        "too many overlays",
        Level::Stop,
        "The map has too many overlays",
        "Remove some of them.",
    ),
    (
        "too many detail props",
        Level::Warn,
        "Some grass was left out",
        "The ground textures grow more grass and small plants than a map may have. Use them on less ground.",
    ),
];

/// Adds the problems in `text` to the ones we know.
pub fn read(text: &str, scene: &Scene, out: &mut Vec<Problem>) {
    let find = |which: &dyn Fn(&Item) -> bool| -> Vec<u32> {
        scene
            .items
            .iter()
            .filter(|i| which(i))
            .map(|i| i.key)
            .collect()
    };
    let with_model = |model: &str| {
        let model = model.to_lowercase().replace('\\', "/");
        find(&|i| i.model == model && i.label.eq_ignore_ascii_case("prop_static"))
    };
    let mut lost: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        let lower = line.to_lowercase();
        let quoted = || line.split('"').nth(1).unwrap_or_default();
        let problem = if let Some(who) = line
            .strip_prefix("Entity ")
            .and_then(|l| l.strip_suffix(" leaked!"))
        {
            let (class, at) = who.split_once(" (").unwrap_or((who, ""));
            let at = numbers(at);
            let near = |i: &Item| {
                let o = i.origin.unwrap_or_default();
                i.label.eq_ignore_ascii_case(class)
                    && at.len() == 3
                    && (0..3).all(|n| (o[n] - at[n]).abs() < 0.02)
            };
            let mut p = Problem::new(Level::Stop, "The map has a hole", LEAK).at(find(&near));
            p.leak = true;
            p
        } else if lower.contains("material") && lower.contains("not found") && line.contains('"') {
            let name = quoted().to_lowercase();
            let used = |i: &Item| {
                i.materials
                    .iter()
                    .any(|m| scene.materials[*m].to_lowercase() == name)
            };
            let help = "Your game doesn't have it. Players will see a pink and black pattern. Put on another texture.";
            Problem::new(Level::Warn, format!("Texture missing: {name}"), help).at(find(&used))
        } else if lower.contains("must be used on a dynamic entity")
            || lower.contains("$staticprop")
        {
            let model = quoted();
            lost.push(model.into());
            Problem::new(
                Level::Warn,
                format!("Wrong kind for {}", file(model)),
                DYNAMIC,
            )
            .at(with_model(model))
        } else if lower.contains("error loading studio model")
            || lower.contains("unable to load model")
            || lower.contains("invalid model file")
        {
            let model = quoted();
            // The compiler complains twice about a model of the wrong kind.
            if lost.iter().any(|l| l == model) {
                continue;
            }
            lost.push(model.into());
            let help = "Your game doesn't have this model, or it is damaged. Choose another one.";
            Problem::new(Level::Warn, format!("Prop missing: {}", file(model)), help)
                .at(with_model(model))
        } else if let Some((_, level, title, help)) = LIMITS.iter().find(|l| lower.contains(l.0)) {
            let mut p = Problem::new(*level, *title, &format!("{help} The compiler said: {line}"));
            p.corners = lower.contains("too many unique verts");
            p
        } else if lower.contains("max_map_")
            || lower.starts_with("too many")
            || lower.contains("map has too much")
        {
            let help = format!("The game allows only so many of something in one map. Turn small brushes into detail or props, or remove some. The compiler said: {line}");
            Problem::new(Level::Stop, "The map is too big or too detailed", &help)
        } else if let Some((id, what)) = brush(line) {
            let (_, title, help) = BRUSH
                .iter()
                .find(|b| what.to_lowercase().contains(b.0))
                .unwrap();
            let keys = find(&|i| i.kind == Kind::Brush && i.id == id);
            Problem::new(Level::Warn, *title, help).at(keys)
        } else if lower.starts_with("error") || lower.starts_with("warning") {
            Problem::new(Level::Warn, "The compiler warned about something", line)
        } else {
            continue;
        };
        // The same problem in many places is one problem.
        match out
            .iter_mut()
            .find(|p| p.title == problem.title && p.help == problem.help)
        {
            Some(have) => {
                for k in problem.keys {
                    if !have.keys.contains(&k) {
                        have.keys.push(k);
                    }
                }
            }
            None => out.push(problem),
        }
    }
    out.sort_by_key(|p| p.level);
}

/// For when a compiler stops without a reason we know.
/// With files from Workshop addons vbsp forgets to close the folders it looked in, and calls that
/// a failure after the map is done.
pub fn finished_anyway(text: &str) -> bool {
    let mut end = text.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    end.next()
        .is_some_and(|l| l.contains("unclosed file find handles at shutdown"))
        && end
            .find(|l| !l.starts_with("Open find handle:"))
            .is_some_and(|l| l.ends_with("seconds elapsed") || l == "1 second elapsed")
}

/// Whether vbsp stopped because it could not close all the tiny gaps between faces.
pub fn too_many_joins(text: &str) -> bool {
    text.contains("Too many t-junctions to fix up")
        || text.contains("Edge with too many vertices due to t-junctions")
}

pub fn open_joins() -> Problem {
    let help = "The map has too many places where the corner of one face meets the edge of another, so the compiler left them as they are (-notjunc). You may see tiny flickering dots along some edges. Turning detailed brushes into props helps.";
    Problem::new(Level::Warn, "Some edges may sparkle", help)
}

pub fn gave_up(tool: &str, text: &str) -> Problem {
    let last = text.lines().map(str::trim).rfind(|l| !l.is_empty());
    let what = match tool {
        "vbsp" => "working out the shapes",
        "vvis" => "working out what can be seen from where",
        _ => "working out the light",
    };
    let help = format!(
        "{tool} stopped while {what}. The last thing it said: {}",
        last.unwrap_or("nothing")
    );
    Problem::new(Level::Stop, "The compiler gave up", &help)
}

fn file(model: &str) -> &str {
    model.rsplit(['/', '\\']).next().unwrap_or(model)
}

/// `Brush 12: what is wrong` or `Brush 12, Side 3: what is wrong`.
fn brush(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("Brush ")?;
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    let (id, what) = rest.split_at(end);
    let what = what.split_once(':')?.1.trim();
    (!id.is_empty()).then_some((id, what))
}

fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| c.is_whitespace() || "(),".contains(c))
        .filter_map(|w| w.parse().ok())
        .collect()
}

/// The points in a leak file, one on each line.
pub fn line(text: &str) -> Vec<[f64; 3]> {
    text.lines()
        .filter_map(|l| <[f64; 3]>::try_from(numbers(l)).ok())
        .collect()
}

/// How far a compiler is, from 0 to 10. It writes `Name: 0...1...2` bit by bit.
pub fn tenths(text: &[u8]) -> Option<u8> {
    let line = text.rsplit(|b| *b == b'\n').next()?;
    let line = std::str::from_utf8(line).ok()?;
    let (_, steps) = line.rsplit_once(':')?;
    if !steps.contains("...") {
        return None;
    }
    let last = steps
        .split("...")
        .filter_map(|n| n.trim().parse().ok())
        .last();
    last.filter(|n| *n <= 10)
}
