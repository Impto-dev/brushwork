//! Things in a map that run code or console commands in the game. A script from somebody else
//! must not put them there: the map is played on your own computer, and by others.

use std::collections::HashMap;
use vmf::{Block, Document};

/// Kinds of entity, and what other entities can tell them to do. The game ignores upper and lower case.
const WORDS: [&str; 6] = [
    "lua_run",
    "runcode",
    "runpassedcode",
    "servercommand",
    "clientcommand",
    "runscript",
];

/// How often a thing mentions one of them, in its own values and in its outputs.
fn count(b: &Block) -> usize {
    let bad = |text: &str| {
        let text = text.to_lowercase();
        WORDS.iter().any(|w| text.contains(w))
    };
    let class = b.get("classname").unwrap_or_default().to_lowercase();
    let own = b
        .pairs()
        .filter(|(k, v)| bad(k.as_ref()) || bad(v.as_ref()))
        .count();
    let outputs = b.blocks("connections").map(count).sum::<usize>();
    own + outputs + usize::from(class.starts_with("lua_"))
}

fn all(map: &Document) -> HashMap<u32, usize> {
    let hidden = map.blocks("hidden").flat_map(|h| h.blocks("entity"));
    let things = map
        .blocks("world")
        .chain(map.blocks("entity"))
        .chain(hidden);
    let counted = things.map(|b| (b.key(), count(b)));
    counted.filter(|(_, n)| *n > 0).collect()
}

/// Whether there is more of it than before. What was already in the map is the user's own.
pub fn adds(before: &Document, after: &Document) -> bool {
    let before = all(before);
    let more = |(key, n): (&u32, &usize)| *n > before.get(key).copied().unwrap_or(0);
    all(after).iter().any(more)
}
