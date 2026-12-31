//! Searching the game's textures, props and kinds of entity.

use crate::look::{number, words};
use crate::{ask, lock, Desk, Game, Job, Reply};
use ask::Asset;
use content::{fgd::Class, look::picture, model::Model, Origin};
use std::collections::BTreeMap;
use std::fmt::Write;

const PAGE: usize = 24;

pub fn find(desk: &Desk, ask: ask::Find, _: &Job) -> Result<Reply, String> {
    let gmod = desk.gmod()?;
    if ask.kind == Asset::Entity {
        return entities(&content::fgd::load(&gmod), &ask);
    }
    let models = ask.kind == Asset::Prop;
    let content = desk.content();
    let (folder, ending) = if models {
        ("models", ".mdl")
    } else {
        ("materials", ".vmt")
    };
    let all = content.list(folder, ending);
    let words = words(&ask.search);
    if words.is_empty() {
        return Ok(folders(&all, models).into());
    }
    let mut found: Vec<&String> = all
        .iter()
        .filter(|n| words.iter().all(|w| n.contains(w)))
        .collect();
    // Pieces of broken props and textures of props are rarely wanted.
    let odd =
        |n: &str| n.contains("gib") || n.contains("chunk") || (!models && n.starts_with("models/"));
    found.sort_by_key(|n| odd(n));
    let pages = found.len().div_ceil(PAGE).max(1);
    let page = ask.page.clamp(1, pages);
    let mut out = format!("{} found, page {page} of {pages}.", found.len());
    if matches!(desk.game(), Game::Ready { addons: None, .. }) {
        out += " Workshop addons are still loading and may bring more.";
    }
    let shown: Vec<String> = found
        .iter()
        .skip((page - 1) * PAGE)
        .take(PAGE)
        .map(|n| match models {
            true => format!("models/{n}.mdl"),
            false => n.to_string(),
        })
        .collect();
    let mut store = lock(&desk.store);
    for (n, name) in shown.iter().enumerate() {
        let _ = write!(out, "\n{}. {name}", n + 1);
        if models {
            match store.model(&content, name, 0) {
                Some(m) => out += &prop(&m),
                None => out += " can't be read",
            }
        } else if let Some(t) = picture(&content, name, 64) {
            let _ = write!(out, " {}x{}", t.width, t.height);
        }
        let whole = match models {
            true => content::shelf::model_shows(&content, name),
            false => content::shelf::material_shows(&content, name),
        };
        if !whole {
            out += ", BROKEN: its texture is missing in the game, choose another";
        }
        let file = match models {
            true => name.clone(),
            false => format!("materials/{name}.vmt"),
        };
        if let Some(Origin::Mounted(game)) = content.origin(&file) {
            let _ = write!(out, ", players need {}", content::game_name(game));
        }
    }
    let picture = (ask.pictures && !shown.is_empty())
        .then(|| picture::sheet(&shown, models, &content, &mut store).png());
    Ok(Reply {
        text: out,
        picture,
        effect: None,
    })
}

/// Size, and what it can be used as.
fn prop(m: &Model) -> String {
    let (low, high) = picture::model_box(m);
    let size: [String; 3] = std::array::from_fn(|n| number((high[n] - low[n]).round()));
    let kind = match (m.still, m.moves) {
        (true, true) => "stands still or can be pushed",
        (true, false) => "stands still",
        (false, true) => "can be pushed",
        (false, false) => "prop_dynamic only",
    };
    format!(" {} ({kind})", size.join("x"))
}

/// Where to look, for when there is nothing to search for yet.
fn folders(all: &[String], models: bool) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in all {
        *counts
            .entry(name.split_once('/').map_or("(no folder)", |n| n.0))
            .or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    let list: Vec<String> = counts
        .iter()
        .take(80)
        .map(|(n, c)| format!("{n} ({c})"))
        .collect();
    let tip = if models {
        "Good places to start: props_c17, props_junk, props_lab, props_interiors, props_wasteland."
    } else {
        "Good places to start: brick, concrete, wood, metal, plaster, tile, nature, building_template, dev, tools."
    };
    format!(
        "{} in all. Search with words. {tip}\nFolders: {}",
        all.len(),
        list.join(", ")
    )
}

fn entities(all: &[Class], ask: &ask::Find) -> Result<Reply, String> {
    let search = ask.search.trim().to_lowercase();
    let mut out = String::new();
    if let Some(c) = all.iter().find(|c| c.name.to_lowercase() == search) {
        let made = if c.solid {
            "made from blocks with map.tie"
        } else {
            "placed with map.entity"
        };
        let _ = write!(out, "{}, {made}. {}", c.name, c.about);
        for (what, list) in [
            ("Notices (when in map.link)", &c.outputs),
            ("Can be told to (does in map.link)", &c.inputs),
        ] {
            let names: Vec<String> = list
                .iter()
                .map(|s| match s.kind.as_str() {
                    "" | "void" => s.name.clone(),
                    kind => format!("{} ({kind})", s.name),
                })
                .collect();
            if !names.is_empty() {
                let _ = write!(out, "\n{what}: {}.", names.join(", "));
            }
        }
        for k in &c.keys {
            let _ = write!(out, "\n{} ({}): {}", k.name, k.kind, k.label);
            if !k.default.is_empty() {
                let _ = write!(out, " Default {}.", k.default);
            }
            if !k.choices.is_empty() {
                let choices: Vec<String> = k
                    .choices
                    .iter()
                    .take(40)
                    .map(|(v, n)| format!("{v} = {n}"))
                    .collect();
                let _ = write!(out, " [{}]", choices.join(", "));
            }
            let about: String = k.about.chars().take(200).collect();
            if !about.is_empty() {
                let _ = write!(out, " {about}");
            }
        }
        return Ok(out.into());
    }
    let words = words(&search);
    let mut found: Vec<&Class> = all
        .iter()
        .filter(|c| {
            let text = format!("{} {}", c.name, c.about).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    // A match in the name says more than one in the explanation.
    found.sort_by_key(|c| !words.iter().all(|w| c.name.to_lowercase().contains(w)));
    let pages = found.len().div_ceil(PAGE).max(1);
    let page = ask.page.clamp(1, pages);
    let _ = write!(
        out,
        "{} found, page {page} of {pages}. Search for an exact name to see its settings.",
        found.len()
    );
    for c in found.iter().skip((page - 1) * PAGE).take(PAGE) {
        let about: String = c.about.chars().take(140).collect();
        let _ = write!(
            out,
            "\n{}{}: {about}",
            c.name,
            if c.solid { " (from blocks)" } else { "" }
        );
    }
    Ok(out.into())
}
