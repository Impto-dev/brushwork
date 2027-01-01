//! Makes a map that is too big for the game fit. Turned back maps often are: the compiler cut them
//! up once, and cuts them up again.
//!
//! Corner points run out first, and our own count of those is far too low on big maps. So the
//! game's compiler counts, and when it stops, it counts the map without the shapes that can become
//! props. Only detail can: taking away a part of the world can open the map to the outside.

use crate::{build_part, room, Level, Outcome, Settings, Step};
use content::Content;
use room::{Count, What};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use vmf::Document;

/// Shapes that touch, which can become props together.
#[derive(Debug, Clone, Serialize)]
pub struct Piece {
    /// Its main texture.
    pub name: String,
    pub count: usize,
    /// About how many corners it takes in the finished map.
    pub corners: usize,
    pub keys: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fit {
    /// The game can build it as it is.
    pub fits: bool,
    /// Corners it needs: counted when it fits, otherwise worked out.
    pub corners: usize,
    pub most: usize,
    /// Everything the game counted, when it fits.
    pub counted: Vec<Count>,
    /// The ones that save the most first.
    pub pieces: Vec<Piece>,
    /// The first so many pieces are enough, tried with the game's compiler. Nothing when even all
    /// of them are not.
    pub enough: Option<usize>,
}

/// Room to leave, because what is worked out is never exact.
const SPARE: f64 = 0.02;
/// Too few corners to be worth a prop of its own.
const WORTH: usize = 24;

fn without(map: &Document, pieces: &[Piece]) -> Document {
    let mut keys: HashSet<u32> = pieces.iter().flat_map(|p| p.keys.clone()).collect();
    // An entity that loses all its brushes goes too.
    for e in map.blocks("entity") {
        let mut brushes = e.blocks("solid").peekable();
        if brushes.peek().is_some() && brushes.all(|s| keys.contains(&s.key())) {
            keys.insert(e.key());
        }
    }
    let mut map = map.clone();
    map.remove_all(&keys);
    map
}

fn corners(counts: &[Count]) -> Option<&Count> {
    counts.iter().find(|c| c.what == What::Corners)
}

fn guess(map: &Document) -> usize {
    corners(&room::look(map).counts).map_or(0, |c| c.used)
}

/// How many of the largest pieces have to go to come down to `most`, when `least` is what is left
/// without any.
fn needed(least: usize, pieces: &[Piece], most: f64) -> usize {
    let mut all = least + pieces.iter().map(|p| p.corners).sum::<usize>();
    let over = |all: usize| all as f64 > most;
    let mut n = 0;
    while n < pieces.len() && over(all) {
        all -= pieces[n].corners;
        n += 1;
    }
    n
}

/// Has the game's compiler count the map, and looks for what would make it fit. `tell` hears when
/// the map turns out to be too big, and every time another choice is tried. A map that is `likely`
/// to fit is counted alone, which is quicker when it does.
pub fn look(
    map: &Document,
    content: &Content,
    s: &Settings,
    stop: &AtomicBool,
    likely: bool,
    tell: &dyn Fn(usize),
) -> Result<Fit, String> {
    let run = |map: &Document, place: &str, stop: &AtomicBool| {
        let folder = s.folder.join(place);
        let s = Settings {
            folder: &folder,
            ..*s
        };
        build_part(map, content, &s, stop, &|_, _| {}, Some(Step::Shapes))
    };
    let used = |o: &Outcome| corners(&o.counted).map(|c| c.used);
    let most = room::most(What::Corners);
    let mut pieces = room::pieces(map, WORTH);
    let all = without(map, &pieces);
    // The second is only needed when the whole map is too big, but started now it is ready then.
    let enough = AtomicBool::new(false);
    let (first, rest) = thread::scope(|t| {
        let start = || t.spawn(|| run(&all, "rest", &enough));
        let early = (!likely).then(start);
        let first = run(map, "whole", stop);
        let big = |o: &Outcome| o.problems.iter().any(|p| p.corners);
        if !first.as_ref().is_ok_and(big) {
            enough.store(true, Ordering::Relaxed);
            return (first, None);
        }
        tell(0);
        let rest = early.unwrap_or_else(start);
        // Somebody can stop while only this one is left.
        while !rest.is_finished() {
            enough.store(stop.load(Ordering::Relaxed), Ordering::Relaxed);
            thread::sleep(Duration::from_millis(50));
        }
        (first, rest.join().ok())
    });
    let first = first?;
    if let Some(used) = used(&first) {
        return Ok(Fit {
            fits: true,
            corners: used,
            most,
            counted: first.counted,
            pieces: Vec::new(),
            enough: Some(0),
        });
    }
    if !first.problems.iter().any(|p| p.corners) {
        // Something else is wrong, and a build says what.
        let why = first.problems.iter().find(|p| p.level == Level::Stop);
        return Err(why.map_or("The map could not be counted.".into(), |p| p.title.clone()));
    }
    let rest = rest.ok_or("The map could not be counted.")??;
    let Some(least) = used(&rest) else {
        return Ok(Fit {
            fits: false,
            corners: guess(map).max(most + 1),
            most,
            counted: Vec::new(),
            pieces,
            enough: None,
        });
    };
    // The compiler cuts sides up, so there are more corners than we see. Everything is cut about as
    // much as what is left, but never so little that the whole map would have fitted.
    let (seen, whole) = (guess(&all).max(1), guess(map));
    let gone = whole.saturating_sub(seen).max(1) as f64;
    let much = (least as f64 / seen as f64).max((most + 1).saturating_sub(least) as f64 / gone);
    let sum = pieces.iter().map(|p| p.corners).sum::<usize>().max(1) as f64;
    for p in &mut pieces {
        p.corners = (p.corners as f64 / sum * gone * much).round() as usize;
    }
    let total = least + pieces.iter().map(|p| p.corners).sum::<usize>();
    let mut enough = pieces.len();
    let mut room = most as f64 * (1.0 - SPARE);
    for n in 1..4 {
        let few = needed(least, &pieces, room);
        if few >= pieces.len() {
            break;
        }
        tell(n);
        if used(&run(&without(map, &pieces[..few]), "rest", stop)?).is_some() {
            enough = few;
            break;
        }
        room -= most as f64 * 0.03;
    }
    Ok(Fit {
        fits: false,
        corners: total.max(most + 1),
        most,
        counted: Vec::new(),
        pieces,
        enough: Some(enough),
    })
}

/// The shapes of detail in these, for when the map changed since.
pub fn is_detail(map: &Document, keys: &[u32]) -> bool {
    let detail = room::detail(map);
    keys.iter().all(|k| detail.contains(k))
}

/// All keys once, so nothing is asked to become two props.
pub fn apart(groups: &[(String, Vec<u32>)]) -> bool {
    let mut seen = HashSet::new();
    groups.iter().flat_map(|g| &g.1).all(|k| seen.insert(*k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_as_many_as_it_needs() {
        let piece = |corners| Piece {
            name: String::new(),
            count: 1,
            corners,
            keys: Vec::new(),
        };
        let all = [piece(50), piece(30), piece(20)];
        assert_eq!(needed(100, &all, 200.0), 0);
        assert_eq!(needed(100, &all, 199.0), 1);
        assert_eq!(needed(100, &all, 130.0), 2);
        assert_eq!(needed(100, &all, 90.0), 3);
    }
}
