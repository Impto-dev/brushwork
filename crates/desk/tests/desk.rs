use desk::{Desk, Effect, Job, Places, Reply};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

struct Test {
    desk: Desk,
    folder: PathBuf,
}

impl Test {
    /// Without the game, so it works on every computer.
    fn new(name: &str) -> Test {
        let folder =
            std::env::temp_dir().join(format!("brushwork-desk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let desk = Desk::new(Places {
            maps: folder.join("maps"),
            scripts: folder.join("scripts"),
            cache: folder.join("cache"),
        });
        desk.load_game(None);
        Test { desk, folder }
    }

    fn call(&self, tool: &str, takes: Value) -> Result<Reply, String> {
        let job = Job {
            stop: &AtomicBool::new(false),
            progress: &|_, _| {},
        };
        let takes = takes.as_object().unwrap().clone();
        self.desk.call(tool, takes, &job)
    }

    fn text(&self, tool: &str, takes: Value) -> String {
        self.call(tool, takes.clone())
            .unwrap_or_else(|e| panic!("{tool} {takes}: {e}"))
            .text
    }

    fn fails(&self, tool: &str, takes: Value) -> String {
        match self.call(tool, takes.clone()) {
            Err(e) => e,
            Ok(r) => panic!("{tool} {takes} should fail, not say {}", r.text),
        }
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

const ROOM: &str = "map.room { from = vec(0, 0, 0), to = vec(256, 256, 160) }\nprint('done')";

#[test]
fn a_helper_builds_looks_undoes_and_saves() {
    let t = Test::new("builds");
    assert!(t.fails("describe_map", json!({})).contains("new_map"));
    t.text("new_map", json!({}));
    let made = t.text("run_script", json!({ "code": ROOM }));
    assert!(made.contains("6 blocks") && made.contains("done"), "{made}");
    let about = t.text("describe_map", json!({}));
    assert!(
        about.contains("6 blocks and 0 entities") && about.contains("256 256 160"),
        "{about}"
    );
    // The numbers it gives can be used to ask for more and to change things.
    let id: u32 = made
        .split("New ids: ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let one = t.text("describe_map", json!({ "ids": [id] }));
    assert_eq!(one.matches("side facing").count(), 6, "{one}");
    t.text(
        "run_script",
        json!({ "code": "map.paint(map.selected(), 'brick/red')", "select": [id] }),
    );
    assert_eq!(
        t.text("describe_map", json!({ "search": "brick/red" }))
            .matches("block")
            .count(),
        1
    );
    let arch = json!({ "name": "arch", "at": [[128, 64, 16], [128, 192, 16]] });
    assert!(t.text("run_script", arch).contains("Made"));
    assert!(t.text("undo", json!({ "steps": 2 })).contains("2 changes"));
    assert!(t
        .text("undo", json!({ "redo": true }))
        .contains("1 changes"));
    for view in ["corner", "top", "front", "side"] {
        let r = t
            .call(
                "take_picture",
                json!({ "view": view, "cut": 100, "width": 320 }),
            )
            .unwrap();
        assert!(r.picture.unwrap().starts_with(b"\x89PNG"), "{view}");
    }
    let saved = t.text("save_map", json!({ "name": "house" }));
    assert!(saved.contains("house.vmf"));
    assert!(t
        .text("open_map", json!({ "map": "house" }))
        .contains("6 blocks"));
    assert!(t.text("check_map", json!({})).contains("no player start"));
}

#[test]
fn mistakes_are_explained_and_change_nothing() {
    let t = Test::new("mistakes");
    t.text("new_map", json!({}));
    let line = t.fails(
        "run_script",
        json!({ "code": "map.block { from = vec(0,0,0), to = vec(9,9,9) }\nmap.blok()" }),
    );
    assert!(line.starts_with("Line 2"), "{line}");
    assert!(t.text("describe_map", json!({})).contains("empty"));
    assert!(t.fails("run_script", json!({})).contains("Give either"));
    assert!(t
        .fails("run_script", json!({ "name": "../../secret" }))
        .contains("not a script"));
    assert!(t
        .fails("run_script", json!({ "code": ROOM, "select": [4000000] }))
        .contains("not in the map"));
    let setting = json!({ "name": "arch", "at": [[0, 0, 0], [99, 0, 0]], "values": { "Tal": 1 } });
    assert!(t
        .fails("run_script", setting)
        .contains("no setting called Tal"));
    assert!(t
        .fails("take_picture", json!({ "view": "start" }))
        .contains("empty"));
    assert!(t
        .fails("take_picture", json!({ "vieuw": "top" }))
        .contains("vieuw"));
    assert!(t
        .fails("find_assets", json!({ "kind": "prop" }))
        .contains("not found"));
    assert!(t.fails("compile_map", json!({})).contains("not found"));
    assert!(t.fails("fly", json!({})).contains("no tool"));
}

#[test]
fn saving_stays_in_the_folder_and_keeps_what_was_there() {
    let t = Test::new("saving");
    let maps = t.folder.join("maps");
    let old = "world\n{\n\t\"id\" \"1\"\n\t\"mine\" \"yes\"\n}\n";
    fs::create_dir_all(&maps).unwrap();
    fs::write(maps.join("mine.vmf"), old).unwrap();
    t.text("new_map", json!({}));
    t.text("run_script", json!({ "code": ROOM }));
    assert!(t.fails("save_map", json!({})).contains("no name"));
    for name in [
        "../out",
        "C:/out",
        "sub/out",
        "..",
        "\\\\pc\\share\\out",
        "nul",
    ] {
        t.fails("save_map", json!({ "name": name }));
    }
    // Losing work or somebody else's map takes a clear yes.
    assert!(t.fails("new_map", json!({})).contains("not saved"));
    assert!(t
        .fails("open_map", json!({ "map": "mine" }))
        .contains("not saved"));
    assert!(t
        .fails("save_map", json!({ "name": "mine" }))
        .contains("already"));
    assert_eq!(fs::read_to_string(maps.join("mine.vmf")).unwrap(), old);
    t.text("save_map", json!({ "name": "mine", "replace": true }));
    assert_eq!(
        fs::read_to_string(maps.join("old versions/mine 1.vmf")).unwrap(),
        old
    );
    // Saving again keeps the version before, but not when nothing is different.
    t.text(
        "run_script",
        json!({ "code": "map.block { from = vec(20,20,20), to = vec(40,40,40) }" }),
    );
    t.text("save_map", json!({}));
    t.text("save_map", json!({}));
    assert_eq!(fs::read_dir(maps.join("old versions")).unwrap().count(), 2);
    // A map from elsewhere is read there, and saved in the maps folder.
    let other = t.folder.join("elsewhere.vmf");
    fs::write(&other, old).unwrap();
    t.text("open_map", json!({ "map": other.to_str().unwrap() }));
    t.text("run_script", json!({ "code": ROOM }));
    t.text("save_map", json!({}));
    assert_eq!(fs::read_to_string(&other).unwrap(), old);
    assert!(maps.join("elsewhere.vmf").is_file());
    assert!(t
        .fails("open_map", json!({ "map": "\\\\pc\\share\\a.vmf" }))
        .contains("other computers"));
    assert!(t
        .fails(
            "open_map",
            json!({ "map": other.with_extension("txt").to_str().unwrap() })
        )
        .contains(".vmf"));
}

#[test]
fn the_guide_is_true() {
    let t = Test::new("guide");
    let mapping = t.text("guide", json!({ "topic": "mapping" }));
    assert!(mapping.starts_with("# Making maps"), "{mapping}");
    for tool in Desk::tools() {
        assert!(
            mapping.contains(&format!("`{}`", tool.name)),
            "{} is not in the guide",
            tool.name
        );
        assert!(tool.about.len() < 400 && tool.takes["type"] == "object");
    }
    let scripts = t.text("guide", json!({ "topic": "scripts" }));
    assert!(scripts.contains("map.hole") && scripts.contains("spiral_stairs: "));
    // Every example runs.
    t.text("new_map", json!({}));
    let examples: Vec<&str> = scripts
        .split("```lua\n")
        .skip(1)
        .map(|e| e.split("```").next().unwrap())
        .collect();
    assert_eq!(examples.len(), 6);
    for code in examples {
        t.text("run_script", json!({ "code": code }));
    }
}

#[test]
fn in_the_open_editor_the_persons_work_is_safe() {
    let mut t = Test::new("live");
    t.desk = Desk::live(t.desk.places.clone());
    t.desk.load_game(None);
    let own = t.folder.join("own/castle.vmf");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, edit::new_map().to_bytes()).unwrap();
    t.text("open_map", json!({ "map": own }));
    let block = edit::Command::AddBlock {
        low: [0.0; 3],
        high: [64.0; 3],
        material: "a".into(),
    };
    let mine = || {
        let mut map = t.desk.map.lock().unwrap();
        map.as_mut().unwrap().edit(&block).unwrap();
    };
    mine();
    let done = t.call("run_script", json!({ "code": ROOM, "label": "A room" }));
    let Some(Effect::Step { before, after, .. }) = done.unwrap().effect else {
        panic!("no step");
    };
    assert!(before < after);
    assert_eq!(
        t.desk.map.lock().unwrap().as_ref().unwrap().undo_name(),
        Some("A room")
    );
    // Nothing gets the unsaved work out of the way, and undo stops where the person's work is.
    let no = t.fails("new_map", json!({ "discard": true }));
    assert!(no.contains("person has work"), "{no}");
    let said = t.text("undo", json!({ "steps": 9 }));
    assert!(
        said.starts_with("Took back 1 changes. The person made"),
        "{said}"
    );
    // Their file is theirs. The helper saves a copy, and the window stays with the original.
    let before = fs::read(&own).unwrap();
    let said = t.text("save_map", json!({}));
    assert!(said.contains("A copy") && t.desk.places.maps.join("castle.vmf").is_file());
    assert_eq!(fs::read(&own).unwrap(), before);
    let map = t.desk.map.lock().unwrap();
    let s = map.as_ref().unwrap();
    assert!(s.path.as_ref() == Some(&own) && s.changed());
}

#[test]
fn a_helper_gets_into_the_open_editor_only_with_the_secret() {
    use desk::link::{ask, find, Door};
    use std::io::{Read, Write};
    let t = Test::new("door");
    assert!(find(&t.folder).is_none());
    let door = Door::open(&t.folder, |call, job| {
        (job.progress)("half", 0.5);
        match call.tool.as_str() {
            "wait" => {
                while !job.stop.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err("stopped".into())
            }
            "break" => panic!("on purpose"),
            _ => Ok(Reply {
                text: format!("{} {}\n{}", call.who, call.tool, call.takes["a"]),
                picture: Some(vec![10, 0, 255, 10]),
                effect: None,
            }),
        }
    })
    .unwrap();
    let way = find(&t.folder).unwrap();
    let use_it = |tool: &str, stop: bool| {
        let heard = std::sync::Mutex::new(Vec::new());
        let progress = |text: &str, part: f64| heard.lock().unwrap().push((text.to_string(), part));
        let job = Job {
            stop: &AtomicBool::new(stop),
            progress: &progress,
        };
        let takes = json!({ "a": "é\n" }).as_object().unwrap().clone();
        let done = ask(&way, "claude", tool, takes, &job);
        assert!(done.is_err() || heard.lock().unwrap()[0] == ("half".into(), 0.5));
        done
    };
    let r = use_it("look", false).unwrap().unwrap();
    assert_eq!(r.text, "claude look\n\"é\\n\"");
    assert_eq!(r.picture.unwrap(), [10, 0, 255, 10]);
    assert_eq!(use_it("wait", true).unwrap().unwrap_err(), "stopped");
    assert!(use_it("break", false)
        .unwrap()
        .unwrap_err()
        .contains("broke"));
    // Another program, such as a web page, gets nothing but the greeting.
    let file = fs::read_to_string(t.folder.join("open-editor.json")).unwrap();
    let port = serde_json::from_str::<Value>(&file).unwrap()["port"]
        .as_u64()
        .unwrap() as u16;
    let bad = r#"{"secret":"no","who":"x","tool":"look","takes":{"a":1}}"#;
    for first in ["POST / HTTP/1.1", bad] {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        writeln!(s, "{first}").unwrap();
        let mut all = String::new();
        let _ = s.read_to_string(&mut all);
        assert_eq!(all, "brushwork 1\n");
    }
    // Closing the door stops what is running and takes the file away.
    std::thread::scope(|s| {
        let waits = s.spawn(|| use_it("wait", false).unwrap().unwrap_err());
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(door);
        assert_eq!(waits.join().unwrap(), "stopped");
    });
    assert!(find(&t.folder).is_none() && use_it("look", false).is_err());
    assert!(!t.folder.join("open-editor.json").exists());
}
