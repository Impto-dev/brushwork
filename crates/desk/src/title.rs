//! What the person at the editor reads about each step of the helper.

use serde_json::{Map, Value};

/// The same step while it runs and when it is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Title {
    pub now: String,
    pub done: String,
    pub icon: &'static str,
}

/// One short line without anything that could mess up the window. `None` when nothing is left.
pub fn clean(text: &str) -> Option<String> {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let line: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    let line: String = line.join(" ").chars().take(60).collect();
    let line = line.trim_end_matches([' ', '.']);
    (!line.is_empty()).then(|| line.into())
}

pub fn title(tool: &str, takes: &Map<String, Value>) -> Title {
    let word = |key: &str| takes.get(key).and_then(Value::as_str).and_then(clean);
    let both = |now: &str, done: &str, icon| Title {
        now: now.into(),
        done: done.into(),
        icon,
    };
    match tool {
        "guide" => both("Reading the guide", "Read the guide", "help"),
        "new_map" => both("Starting a new map", "Started a new map", "file"),
        "open_map" => both("Opening a map", "Opened a map", "open"),
        "save_map" => both("Saving", "Saved the map", "save"),
        "describe_map" => both("Reading the map", "Read what is in the map", "find"),
        "run_script" => {
            let ready = word("name").map(|n| {
                let mut n = n.trim_start_matches("ready:").replace('_', " ");
                if let Some(first) = n.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                n
            });
            let text = word("label").or(ready).unwrap_or("Changing things".into());
            both(&text, &text, "box")
        }
        "undo" if takes.get("redo") == Some(&Value::Bool(true)) => {
            both("Bringing a step back", "Brought a step back", "redo")
        }
        "undo" => both("Taking a step back", "Took a step back", "undo"),
        "take_picture" => {
            let from = match takes.get("view").and_then(Value::as_str) {
                Some("top") => " from above",
                Some("front" | "side") => " from the side",
                Some("start") => " from the player start",
                Some("camera") => " from inside the map",
                _ => "",
            };
            both(&format!("Looking{from}"), &format!("Looked{from}"), "eye")
        }
        "find_assets" => {
            let kind = match takes.get("kind").and_then(Value::as_str) {
                Some("texture") => "textures",
                Some("prop") => "props",
                _ => "entities",
            };
            let what = word("search").map_or(kind.into(), |s| format!("{kind}: {s}"));
            both(
                &format!("Looking for {what}"),
                &format!("Looked for {what}"),
                "find",
            )
        }
        "check_map" => both("Checking the map", "Checked the map", "ok"),
        "compile_map" => both("Compiling", "Compiled the map", "ok"),
        _ => both("Working", "Did something", "box"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn steps_read_like_plain_sentences() {
        let done = |tool: &str, takes: Value| title(tool, takes.as_object().unwrap()).done;
        assert_eq!(
            done("run_script", json!({"label": " Stairs\n down. "})),
            "Stairs down"
        );
        assert_eq!(
            done("run_script", json!({"name": "spiral_stairs"})),
            "Spiral stairs"
        );
        assert_eq!(
            done("run_script", json!({"code": "x", "label": " \n"})),
            "Changing things"
        );
        assert_eq!(
            done("take_picture", json!({"view": "top"})),
            "Looked from above"
        );
        let find = json!({"kind": "prop", "search": "chair"});
        assert_eq!(done("find_assets", find), "Looked for props: chair");
        assert_eq!(clean(&"é".repeat(90)).unwrap().chars().count(), 60);
    }
}
