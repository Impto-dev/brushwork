//! Changing the map, and finding out whether it works.

use crate::look::spot;
use crate::{ask, lock, title, Desk, Effect, Game, Job, Reply, NO_MAP};
use build::check::{Level, Problem};
use scene::{Kind, Scene};
use session::scripts;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::Ordering;
use std::time::Instant;

/// Plain lines become the inside of `build`. They stay on the same lines, so errors point right.
fn whole(code: &str) -> String {
    let has_build = code.split("function").skip(1).any(|rest| {
        let rest = rest.trim_start();
        rest.strip_prefix("build")
            .is_some_and(|r| r.trim_start().starts_with('('))
    });
    if has_build || code.contains("build =") {
        code.into()
    } else {
        format!("tool {{ name = \"Script\" }} function build(at, s) {code}\nend")
    }
}

pub fn run_script(desk: &Desk, ask: ask::Script, job: &Job) -> Result<Reply, String> {
    let code = match (&ask.code, &ask.name) {
        (Some(code), None) => whole(code),
        (None, Some(name)) => {
            let ready = scripts::code(&desk.places.scripts, &format!("ready:{name}"));
            ready.or_else(|_| scripts::code(&desk.places.scripts, name))?
        }
        _ => return Err("Give either code or the name of a script.".into()),
    };
    let borrowed = ask.name.as_deref().is_some_and(scripts::is_borrowed);
    let tool = script::read(&code).map_err(|p| p.to_string())?;
    let known = |name: &&String| !tool.settings.iter().any(|s| s.name == **name);
    if let Some(name) = ask.values.keys().find(known) {
        let all: Vec<&str> = tool.settings.iter().map(|s| s.name.as_str()).collect();
        return Err(format!(
            "There is no setting called {name}. There is: {}.",
            all.join(", ")
        ));
    }
    let mut at = ask.at;
    if ask.code.is_some() && at.is_empty() && tool.place == script::Place::Point {
        at.push([0.0; 3]);
    }
    let (copy, number) = {
        let map = lock(&desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.number())
    };
    if let Some(gone) = ask.select.iter().find(|k| copy.find(**k).is_none()) {
        return Err(format!("{gone} is not in the map."));
    }
    let call = script::Call {
        at,
        keys: ask.select,
        values: ask.values,
        material: ask.texture.unwrap_or("dev/dev_measuregeneric01b".into()),
    };
    desk.game();
    let (done, report) = scripts::run(
        borrowed,
        &code,
        &copy,
        &call,
        &desk.content,
        &desk.places.scripts,
    )?;
    let mut out = String::new();
    let mut effect = None;
    if done.changed.is_empty() && done.removed.is_empty() {
        out += "The map did not change.";
    } else {
        let mut map = lock(&desk.map);
        let s = map.as_mut().ok_or(NO_MAP)?;
        if job.stop.load(Ordering::Relaxed) {
            return Err("This was stopped, so nothing changed.".into());
        }
        if s.number() != number {
            return Err("The map changed in the meantime. Try again.".into());
        }
        let label = ask.label.as_deref().and_then(title::clean);
        s.put_for_helper(&label.unwrap_or(report.name), &done);
        effect = Some(Effect::Step {
            before: number,
            after: s.number(),
            brushes: report.brushes,
            entities: report.entities,
        });
        let _ = write!(
            out,
            "Made {} blocks and {} entities, changed or removed {} things.",
            report.brushes, report.entities, report.changed
        );
        if let Some(made) = done.select.filter(|m| !m.is_empty()) {
            let ids: Vec<String> = made.iter().take(80).map(u32::to_string).collect();
            let more = if made.len() > 80 { " …" } else { "" };
            let _ = write!(out, "\nNew ids: {}{more}", ids.join(" "));
        }
    }
    if !report.log.is_empty() {
        let _ = write!(out, "\nPrinted:\n{}", report.log.join("\n"));
    }
    Ok(Reply {
        effect,
        ..out.into()
    })
}

pub fn undo(desk: &Desk, ask: ask::Undo, _: &Job) -> Result<Reply, String> {
    let mut map = lock(&desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    let mut theirs = false;
    let mut done = 0;
    while done < ask.steps.max(1) {
        // In the editor the person works on the same map. Their steps are not the helper's to undo.
        let any = if ask.redo {
            s.redo_name()
        } else {
            s.undo_name()
        }
        .is_some();
        theirs = desk.live && any && !s.helper_is_next(ask.redo);
        if theirs || !if ask.redo { s.redo() } else { s.undo() } {
            break;
        }
        done += 1;
    }
    let word = if ask.redo {
        "Brought back"
    } else {
        "Took back"
    };
    let last = s
        .undo_name()
        .map_or("Nothing is left to undo.".into(), |n| {
            format!(
                "The last change is now: {n}. {} can be undone.",
                s.done().len()
            )
        });
    let stop = match theirs {
        true => " The person made the next one themselves, so it stays.",
        false => "",
    };
    let text = format!("{word} {done} changes.{stop} {last}");
    Ok(Reply {
        effect: (done > 0).then_some(Effect::Undone),
        ..text.into()
    })
}

/// Names the game does not have, and props of a kind that does not fit their model.
fn assets(desk: &Desk, scene: &Scene) -> Vec<Problem> {
    let content = desk.content();
    if content.is_empty() {
        return Vec::new();
    }
    let mut store = lock(&desk.store);
    let mut out = Vec::new();
    let mut add = |title: String, help: &str, keys: Vec<u32>| {
        out.push(Problem::new(Level::Warn, title, help).at(keys));
    };
    for (n, name) in scene.materials.iter().enumerate() {
        if store.skin(&content, name).missing {
            let users = scene.items.iter().filter(|i| i.materials.contains(&n));
            add(
                format!("The game has no texture called {name}"),
                "It shows as purple and black squares. Find another with find_assets.",
                users.map(|i| i.key).collect(),
            );
        }
    }
    // Model and what is wrong with it.
    let mut wrong: BTreeMap<(&str, u8), Vec<u32>> = BTreeMap::new();
    for i in scene
        .items
        .iter()
        .filter(|i| i.kind == Kind::Entity && !i.model.is_empty())
    {
        let problem = match (store.model(&content, &i.model, i.skin), i.label.as_str()) {
            (None, _) => 0,
            (Some(m), "prop_static") if !m.still => 1,
            (Some(m), "prop_physics" | "prop_physics_multiplayer") if !m.moves => 2,
            _ => continue,
        };
        wrong
            .entry((i.model.as_str(), problem))
            .or_default()
            .push(i.key);
    }
    for ((model, problem), keys) in wrong {
        let (title, help) = match problem {
            0 => ("The game has no model called", "Find another with find_assets."),
            1 => (
                "prop_static can't be used for",
                "The compiler leaves it out. map.prop picks the right kind, or use prop_dynamic.",
            ),
            _ => (
                "prop_physics can't be used for",
                "The game removes it at the start. map.prop picks the right kind, or use prop_static.",
            ),
        };
        add(format!("{title} {model}"), help, keys);
    }
    out
}

fn list(problems: &[Problem], out: &mut String) {
    for p in problems {
        let word = if p.level == Level::Stop {
            "STOP"
        } else {
            "Warning"
        };
        let _ = write!(out, "\n{word}: {}. {}", p.title, p.help);
        if !p.keys.is_empty() {
            let ids: Vec<String> = p.keys.iter().take(20).map(u32::to_string).collect();
            let more = if p.keys.len() > 20 { " …" } else { "" };
            let _ = write!(out, " Ids: {}{more}", ids.join(" "));
        }
        if let Some(class) = p.add {
            let _ = write!(out, " Add: {class}");
        }
    }
}

pub fn check(desk: &Desk, _: ask::Nothing, _: &Job) -> Result<Reply, String> {
    let map = desk.copy()?.as_built();
    let scene = scene::build(&map);
    let (solid, lit) = match desk.game() {
        Game::Ready { gmod, .. } => (
            build::solid_kinds(&gmod),
            build::check::is_lit(&scene, &gmod),
        ),
        _ => Default::default(),
    };
    let mut problems = build::check::before(&scene, &map, &solid, lit);
    problems.extend(assets(desk, &scene));
    let mut out = match problems.len() {
        0 => "No problems found. Leaks only show when you compile.".into(),
        n => build::check::count(n, "problem", "problems") + ":",
    };
    list(&problems, &mut out);
    Ok(out.into())
}

pub fn compile(desk: &Desk, ask: ask::Compile, job: &Job) -> Result<Reply, String> {
    let _one = desk
        .building
        .try_lock()
        .map_err(|_| "A map is being compiled already.")?;
    let gmod = desk.gmod()?;
    let (map, path) = {
        let map = lock(&desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.path.clone())
    };
    let folder = desk
        .places
        .cache
        .join(format!("build/helper-{}", std::process::id()));
    let settings = build::Settings {
        gmod: &gmod,
        folder: &folder,
        name: &build::map_name(path.as_deref()),
        full: ask.quality == ask::Quality::Best,
        anyway: false,
        solid: &build::solid_kinds(&gmod),
    };
    let progress = |step: build::Step, tenths: u8| {
        let (n, text) = match step {
            build::Step::Shapes => (0.0, "Building the shapes"),
            build::Step::Sight => (1.0, "Working out what can be seen from where"),
            build::Step::Light => (2.0, "Working out the light"),
        };
        (job.progress)(text, (n + f64::from(tenths) / 10.0) / 3.0);
    };
    let start = Instant::now();
    let built = {
        let content = desk.content();
        build::build(&map, &content, &settings, job.stop, &progress)
    };
    let size = built
        .as_ref()
        .ok()
        .and_then(|b| std::fs::metadata(b.map.as_ref()?).ok());
    let _ = std::fs::remove_dir_all(&folder);
    let mut built = built?;
    built
        .problems
        .extend(assets(desk, &scene::build(&map.as_built())));
    let seconds = start.elapsed().as_secs_f64();
    let mut out = match (&size, built.problems.len()) {
        (Some(m), n) => format!(
            "It compiled in {seconds:.0} seconds ({} KB), with {}.",
            m.len() / 1024,
            if n == 0 {
                "no problems".into()
            } else {
                build::check::count(n, "problem", "problems")
            }
        ),
        (None, _) => format!("It did NOT compile. It stopped after {seconds:.0} seconds."),
    };
    list(&built.problems, &mut out);
    if built.leak.len() > 1 {
        // The way starts in the empty space outside and ends at the thing inside.
        let step = built.leak.len().div_ceil(12);
        let mut way: Vec<String> = built.leak.iter().step_by(step).map(|p| spot(*p)).collect();
        way.extend(built.leak.last().map(|p| spot(*p)));
        let _ = write!(
            out,
            "\nThe leak runs from outside to inside through: {}. The gap is where this line crosses a wall, floor or ceiling.",
            way.join(" ")
        );
    }
    if built.packed > 0 {
        let _ = write!(
            out,
            "\n{} Workshop files were packed into it.",
            built.packed
        );
    }
    Ok(out.into())
}
