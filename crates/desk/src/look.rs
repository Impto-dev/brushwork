//! Looking at the map: as a list and as a picture.

use crate::{ask, lock, Desk, Job, Reply, NO_MAP};
use picture::{turned, Lens, Plan, Shot};
use scene::math::*;
use scene::{Item, Kind, Scene};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

const PAGE: usize = 60;

pub fn number(n: f64) -> String {
    let n = (n * 100.0).round() / 100.0;
    format!("{}", if n == 0.0 { 0.0 } else { n })
}

pub fn spot(v: Vec3) -> String {
    format!("({})", v.map(number).join(" "))
}

/// Everything around these things, or `None` when there are none.
pub fn bounds<'a>(items: impl Iterator<Item = &'a Item>) -> Option<(Vec3, Vec3)> {
    items
        .filter(|i| !i.hidden)
        .map(|i| (i.low, i.high))
        .reduce(|a, b| {
            let low = std::array::from_fn(|n| a.0[n].min(b.0[n]));
            let high = std::array::from_fn(|n| a.1[n].max(b.1[n]));
            (low, high)
        })
}

fn is_solid(i: &Item) -> bool {
    i.kind == Kind::Brush
}

/// One line for one thing.
fn line(i: &Item, scene: &Scene, out: &mut String) {
    let _ = write!(out, "{} ", i.key);
    if is_solid(i) {
        let names = i
            .materials
            .iter()
            .take(3)
            .map(|m| scene.materials[*m].as_str());
        let more = if i.materials.len() > 3 { ", …" } else { "" };
        let names = names.collect::<Vec<_>>().join(", ");
        let _ = write!(
            out,
            "block {} to {} {names}{more}",
            spot(i.low),
            spot(i.high)
        );
        if let Some(p) = i.parent {
            let _ = write!(out, " part of {}", scene.items[p].key);
        }
    } else {
        let _ = write!(out, "{}", i.label);
        if !i.name.is_empty() {
            let _ = write!(out, " \"{}\"", i.name);
        }
        match i.origin {
            Some(at) if i.high[0] - i.low[0] <= 16.0 => {
                let _ = write!(out, " at {}", spot(at));
            }
            _ => {
                let _ = write!(out, " {} to {}", spot(i.low), spot(i.high));
            }
        }
        if i.angles != [0.0; 3] {
            let _ = write!(out, " angles {}", spot(i.angles));
        }
        if !i.model.is_empty() {
            let _ = write!(out, " {}", i.model);
        }
    }
    if i.hidden {
        out.push_str(" hidden");
    }
    if i.broken {
        out.push_str(" BROKEN");
    }
    out.push('\n');
}

fn details(i: &Item, scene: &Scene, map: &vmf::Document, out: &mut String) {
    line(i, scene, out);
    for (key, value) in &i.values {
        let _ = writeln!(out, "  {key} = {value}");
    }
    for (event, does) in &i.outputs {
        // The parts are kept apart by a character that can't be seen.
        let _ = writeln!(out, "  {event} -> {}", does.replace('\u{1b}', ","));
    }
    let Some(block) = map.find(i.key).filter(|_| is_solid(i)) else {
        return;
    };
    for (_, side) in scene::brush::sides(block) {
        let corners: Vec<String> = side.corners.iter().map(|c| spot(*c)).collect();
        let facing = spot(side.normal);
        let _ = writeln!(
            out,
            "  side facing {facing} {} {}",
            side.material,
            corners.join(" ")
        );
    }
}

fn matches(i: &Item, scene: &Scene, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let mut text = format!("{} {} {} ", i.label, i.name, i.model);
    text.push_str(if is_solid(i) { "block " } else { "entity " });
    i.materials
        .iter()
        .for_each(|m| text += &scene.materials[*m]);
    i.values
        .iter()
        .for_each(|(k, v)| text += &format!(" {k} {v}"));
    let text = text.to_lowercase();
    words.iter().all(|w| text.contains(w))
}

pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// The most common first.
fn tally<'a>(names: impl Iterator<Item = &'a str>, most: usize) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    names.for_each(|n| *counts.entry(n).or_default() += 1);
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.1));
    let shown: Vec<String> = all
        .iter()
        .take(most)
        .map(|(n, c)| format!("{n} ×{c}"))
        .collect();
    let more = all.len().saturating_sub(most);
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    shown.join(", ") + &more
}

pub fn describe(desk: &Desk, ask: ask::Describe, _: &Job) -> Result<Reply, String> {
    let (map, head) = {
        let map = lock(&desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        let name = match &s.path {
            Some(p) => p.display().to_string(),
            None => "A new map without a name".into(),
        };
        let saved = if s.changed() { "not saved" } else { "saved" };
        let mut head = format!("{name}, {saved}.\n");
        if let Some(undo) = s.undo_name() {
            let _ = writeln!(head, "Last change: {undo}.");
        }
        (s.map().clone(), head)
    };
    let scene = scene::build(&map);
    let mut out = String::new();
    if !ask.ids.is_empty() {
        for id in ask.ids.iter().take(50) {
            match scene.items.iter().find(|i| i.key == *id) {
                Some(i) => details(i, &scene, &map, &mut out),
                None => {
                    let _ = writeln!(out, "{id} is not in the map.");
                }
            }
        }
        return Ok(out.into());
    }
    let words = words(ask.search.as_deref().unwrap_or_default());
    let touches = |i: &Item| {
        ask.within
            .is_none_or(|[low, high]| (0..3).all(|n| i.high[n] >= low[n] && i.low[n] <= high[n]))
    };
    let all = scene.items.iter();
    let found: Vec<&Item> = all
        .filter(|i| touches(i) && matches(i, &scene, &words))
        .collect();
    if words.is_empty() && ask.within.is_none() && ask.page == 1 {
        out += &head;
        let Some((low, high)) = bounds(scene.items.iter()) else {
            out += "It is empty. X and Y run along the floor, Z is up. A player is 32 wide and 72 tall.";
            return Ok(out.into());
        };
        let blocks = scene.items.iter().filter(|i| is_solid(i));
        let _ = writeln!(
            out,
            "{} blocks and {} entities, from {} to {}, {} in size.",
            blocks.clone().count(),
            scene.items.len() - blocks.count(),
            spot(low),
            spot(high),
            spot(sub(high, low)),
        );
        let classes = scene
            .items
            .iter()
            .filter(|i| !is_solid(i))
            .map(|i| i.label.as_str());
        let _ = writeln!(out, "Entities: {}", tally(classes, 25));
        let textures = scene.items.iter().flat_map(|i| &i.materials);
        let textures = textures.map(|m| scene.materials[*m].as_str());
        let _ = writeln!(out, "Textures, by blocks: {}", tally(textures, 25));
    }
    let pages = found.len().div_ceil(PAGE).max(1);
    let page = ask.page.clamp(1, pages);
    let _ = writeln!(out, "\n{} things, page {page} of {pages}:", found.len());
    for i in found.iter().skip((page - 1) * PAGE).take(PAGE) {
        line(i, &scene, &mut out);
    }
    Ok(out.into())
}

/// What fills the picture when nothing was asked for: the map without its sky and far-away parts.
fn whole(scene: &Scene) -> Option<(Vec3, Vec3)> {
    let sky = |i: &&Item| {
        let skies = i
            .materials
            .iter()
            .filter(|m| scene.materials[**m].contains("toolsskybox"));
        skies.count() == 0
    };
    bounds(scene.items.iter().filter(sky)).or(bounds(scene.items.iter()))
}

pub fn take_picture(desk: &Desk, ask: ask::Picture, _: &Job) -> Result<Reply, String> {
    let map = desk.copy()?;
    let scene = scene::build(&map);
    let width = ask.width.unwrap_or(960).clamp(320, 1600);
    let height = width * 2 / 3;
    let pick: HashSet<u32> = ask.ids.iter().copied().collect();
    let within = ask.within.map(|[a, b]| {
        let low: Vec3 = std::array::from_fn(|n| a[n].min(b[n]));
        let high: Vec3 = std::array::from_fn(|n| a[n].max(b[n]));
        (low, high)
    });
    let picked = bounds(scene.items.iter().filter(|i| pick.contains(&i.key)));
    if !pick.is_empty() && picked.is_none() {
        return Err("Those things are not in the map.".into());
    }
    // Some air around the things that were asked for.
    let picked = picked.map(|(low, high)| {
        let air = (0..3).map(|n| high[n] - low[n]).fold(32.0, f64::max) * 0.4;
        (low.map(|n| n - air), high.map(|n| n + air))
    });
    let fill = within.or(picked).or_else(|| whole(&scene));
    let (low, mut high) = fill.ok_or("The map is empty, so there is nothing to see.")?;
    if let Some(cut) = ask.cut {
        high[2] = high[2].min(cut).max(low[2]);
    }
    let bad = |v: &Vec3| v.iter().any(|n| !n.is_finite() || n.abs() > 100_000.0);
    let mut shot = match ask.view {
        ask::View::Corner => Shot::corner(low, high, ask.turn.unwrap_or(225.0), width, height),
        ask::View::Top => Shot::plan(low, high, Plan::Top, width, height),
        ask::View::Front => Shot::plan(low, high, Plan::Front, width, height),
        ask::View::Side => Shot::plan(low, high, Plan::Side, width, height),
        ask::View::Start => {
            let is_start = |i: &&Item| i.label.starts_with("info_player_") && !i.hidden;
            let start = scene.items.iter().find(is_start);
            let start = start.ok_or("There is no info_player_start in the map.")?;
            let eyes = add(start.origin.unwrap_or_default(), [0.0, 0.0, 64.0]);
            let ahead = turned([1.0, 0.0, 0.0], [0.0, start.angles[1], 0.0]);
            Shot::new(eyes, add(eyes, ahead), width, height)
        }
        ask::View::Camera => {
            let (Some(from), Some(to)) = (ask.from, ask.to) else {
                return Err("View \"camera\" needs both from and to.".into());
            };
            if bad(&from) || bad(&to) || from == to {
                return Err("From and to must be two different places in the map.".into());
            }
            Shot::new(from, to, width, height)
        }
    };
    shot.cut = ask.cut;
    shot.lit = ask.light;
    shot.labels = ask.labels.unwrap_or(!ask.light);
    let content = desk.content();
    let mut store = lock(&desk.store);
    let picture = picture::take(&scene, &content, &mut store, &shot, &pick);
    let mut text = match shot.lens {
        Lens::Eye(_) => format!(
            "Camera at {}, looking at {}.",
            spot(shot.from),
            spot(shot.to)
        ),
        Lens::Plan(_) => format!(
            "The lines are {} units apart.",
            number(picture.grid.unwrap_or(0.0))
        ),
    };
    if !picture.missing.is_empty() {
        let names: Vec<&str> = picture
            .missing
            .iter()
            .take(12)
            .map(String::as_str)
            .collect();
        let _ = write!(text, " MISSING, shown in purple: {}.", names.join(", "));
    }
    if ask.light
        && !scene
            .items
            .iter()
            .any(|i| i.label.to_lowercase().starts_with("light"))
    {
        text += " There are no lights, so everything is black.";
    }
    Ok(Reply {
        text,
        picture: Some(picture.png()),
        effect: None,
    })
}
