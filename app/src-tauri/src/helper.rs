//! Lets an AI helper work on the open map while the person watches. Off until they switch it on.

use crate::{lock, whole, Editor, NO_MAP};
use desk::link::{Call, Door};
use desk::{title, Effect, Job, Reply};
use serde::Serialize;
use serde_json::json;
use session::Session;
use std::sync::Mutex;
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State};

/// Older steps leave the list. They stay in the map.
const MOST_STEPS: usize = 300;
const STOPPED: &str = "The person pressed Stop in Brushwork. Don't try this again and don't go on in another way. Tell them what is done so far and ask what they want.";

const TOUCHED: &str = "Note: since your last step the person changed the map themselves. If something of yours is gone, they took it back on purpose, so don't make it again without asking.";

#[derive(Default)]
pub struct Helper {
    door: Mutex<Option<Door>>,
    now: Mutex<Now>,
}

/// What the window shows.
#[derive(Default, Clone, Serialize)]
pub struct Now {
    on: bool,
    stopped: bool,
    /// Who works here, such as "Claude". Empty until something happens.
    who: &'static str,
    working: Vec<Step>,
    steps: Vec<Step>,
    #[serde(skip)]
    last: u64,
    /// The version of the map the helper knows about.
    #[serde(skip)]
    seen: Option<u64>,
}

#[derive(Clone, Serialize)]
struct Step {
    id: u64,
    text: String,
    icon: &'static str,
    detail: String,
    failed: bool,
    /// Versions of the map around it, when it changed something.
    before: Option<u64>,
    after: Option<u64>,
}

fn name(who: &str) -> &'static str {
    let who = who.to_lowercase();
    let known = [
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("gemini", "Gemini"),
    ];
    let found = known.iter().find(|k| who.contains(k.0));
    found.map_or("An AI", |k| k.1)
}

fn count(n: usize, one: &str) -> Option<String> {
    let s = if n == 1 { "" } else { "s" };
    (n > 0).then(|| format!("{n} {one}{s}"))
}

/// One short line under the title.
fn detail(tool: &str, done: &Result<Reply, String>) -> String {
    let Ok(reply) = done else {
        return "This didn't work".into();
    };
    if let Some(Effect::Step {
        brushes, entities, ..
    }) = reply.effect
    {
        let made = [count(brushes, "block"), count(entities, "entity")];
        let made: Vec<String> = made.into_iter().flatten().collect();
        return made.join(", ").replace("entitys", "entities");
    }
    let first = reply.text.lines().next().unwrap_or_default();
    match tool {
        "compile_map" if first.ends_with("with no problems.") => "No problems".into(),
        "compile_map" => first.into(),
        "find_assets" | "check_map" => first
            .split(['.', ',', ':'])
            .next()
            .unwrap_or_default()
            .into(),
        _ => String::new(),
    }
}

/// Changes what the window shows and tells it.
fn tell(app: &AppHandle, change: impl FnOnce(&mut Now)) {
    let editor = app.state::<Editor>();
    let mut now = lock(&editor.helper.now);
    change(&mut now);
    let _ = app.emit("helper", &*now);
}

fn work(app: &AppHandle, call: Call, job: &Job) -> Result<Reply, String> {
    let editor = app.state::<Editor>();
    let title = title(&call.tool, &call.takes);
    let mut mine = None;
    tell(app, |now| {
        now.who = name(&call.who);
        if now.stopped || !now.on {
            return;
        }
        now.last += 1;
        now.working.push(Step {
            id: now.last,
            text: title.now.clone(),
            icon: title.icon,
            detail: String::new(),
            failed: false,
            before: None,
            after: None,
        });
        mine = Some(now.last);
    });
    let Some(id) = mine else {
        return Err(STOPPED.into());
    };
    let number = || lock(&editor.desk.map).as_ref().map(Session::number);
    let begin = number();
    let seen = std::mem::replace(&mut lock(&editor.helper.now).seen, begin);
    let touched = seen.is_some() && seen != begin;
    let tool = call.tool.clone();
    let work = std::panic::AssertUnwindSafe(|| editor.desk.call(&call.tool, call.takes, job));
    let mut done = std::panic::catch_unwind(work).unwrap_or(Err(desk::BROKE.into()));
    let effect = done.as_ref().ok().and_then(|r| r.effect);
    if effect == Some(Effect::Opened) {
        // The map before had no unsaved work, or this would have been refused.
        if let Some(r) = lock(&editor.recovery).as_mut() {
            r.clear();
        }
    }
    let mut stopped = false;
    tell(app, |now| {
        stopped = now.stopped;
        match effect {
            Some(Effect::Step { after, .. }) => now.seen = Some(after),
            Some(_) => now.seen = number(),
            None => {}
        }
        now.working.retain(|w| w.id != id);
        let (before, after) = match effect {
            Some(Effect::Step { before, after, .. }) => (Some(before), Some(after)),
            _ => (None, None),
        };
        now.steps.push(Step {
            id,
            text: if done.is_ok() { title.done } else { title.now },
            icon: title.icon,
            detail: detail(&tool, &done),
            failed: done.is_err(),
            before,
            after,
        });
        let many = now.steps.len().saturating_sub(MOST_STEPS);
        now.steps.drain(..many);
    });
    if let Some(effect) = effect {
        let _ = app.emit("map-changed", json!({ "fresh": effect == Effect::Opened }));
    }
    if stopped {
        done = Err(STOPPED.into());
    }
    if !touched {
        return done;
    }
    match done {
        Ok(r) => Ok(Reply {
            text: format!("{TOUCHED}\n\n{}", r.text),
            ..r
        }),
        Err(e) => Err(format!("{TOUCHED}\n\n{e}")),
    }
}

/// Shuts the door. Without this a helper would look for an editor that is gone.
pub fn close(editor: &Editor) {
    let door = lock(&editor.helper.door).take();
    drop(door);
}

#[tauri::command]
pub fn helper_state(editor: State<Editor>) -> Now {
    lock(&editor.helper.now).clone()
}

#[tauri::command(async)]
pub fn helper_on(on: bool, app: AppHandle, editor: State<Editor>) -> Result<(), String> {
    close(&editor);
    if on {
        let folder = app.path().app_config_dir().map_err(|e| e.to_string())?;
        let own = app.clone();
        let door = Door::open(&folder, move |call, job| work(&own, call, job))
            .map_err(|e| format!("AI could not be switched on. {e}"))?;
        *lock(&editor.helper.door) = Some(door);
    }
    tell(&app, |now| {
        *now = Now {
            on,
            last: now.last,
            ..Now::default()
        }
    });
    Ok(())
}

/// Stop holds everything back until the person lets it go on.
#[tauri::command(async)]
pub fn helper_stop(stop: bool, app: AppHandle, editor: State<Editor>) {
    tell(&app, |now| now.stopped = stop && now.on);
    if stop {
        if let Some(door) = lock(&editor.helper.door).as_ref() {
            door.stop();
        }
    }
}

/// The open map as it is now, after somebody else than the window changed it.
#[tauri::command(async)]
pub fn current_map(editor: State<Editor>) -> Result<Response, String> {
    let map = lock(&editor.desk.map);
    Ok(whole(map.as_ref().ok_or(NO_MAP)?, None))
}

/// Goes back to an older version of the open map.
#[tauri::command(async)]
pub fn undo_to(number: u64, editor: State<Editor>) -> Result<Response, String> {
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    if !s.undo_to(number) {
        return Err("That is too long ago to undo.".into());
    }
    Ok(whole(s, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_says_what_came_out_of_a_step() {
        let step = |brushes, entities| {
            let effect = Effect::Step {
                before: 1,
                after: 2,
                brushes,
                entities,
            };
            Ok(Reply {
                effect: Some(effect),
                ..Reply::default()
            })
        };
        assert_eq!(detail("run_script", &step(20, 5)), "20 blocks, 5 entities");
        assert_eq!(detail("run_script", &step(0, 1)), "1 entity");
        assert_eq!(detail("run_script", &step(0, 0)), "");
        let found = Ok(Reply::from("73 found, page 1 of 4.\n1. a".to_string()));
        assert_eq!(detail("find_assets", &found), "73 found");
        assert_eq!(name("claude-code"), "Claude");
        assert_eq!(name("codex-mcp-client"), "Codex");
        assert_eq!(name("<b>me</b>"), "An AI");
    }
}
