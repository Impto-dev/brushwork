use desk::{Desk, Job, Places, Reply};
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
    assert_eq!(examples.len(), 5);
    for code in examples {
        t.text("run_script", json!({ "code": code }));
    }
}
