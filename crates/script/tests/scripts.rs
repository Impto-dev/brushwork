use scene::math::*;
use script::{
    read, run, Call, Game, Model, Outcome, Place, Setting, Settle, Toward, BUILT_IN, NEW,
};
use serde_json::json;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
use vmf::Document;

fn game() -> Game {
    let crates = Model {
        low: -20.0,
        still: false,
        moves: true,
    };
    Game {
        model: Rc::new(move |path| path.contains("crate").then_some(crates)),
        texture: Rc::new(|name| {
            let start = [0.0, if name.contains("edge") { 64.0 } else { 0.0 }];
            let size = [256.0, 512.0 - start[1]];
            name.contains("door")
                .then_some(script::Shown { start, size })
        }),
        parts: Rc::new(|name| {
            let (start, size) = ([64.0, 32.0], [128.0, 256.0]);
            let window = ("Window".into(), script::Shown { start, size });
            name.contains("wall").then(|| vec![window])
        }),
        // Everything goes down by 10 and what falls ends up as something else.
        settle: Rc::new(|_, keys, how| {
            let class = match how {
                Settle::Rest { way, .. } if *way == Toward::Wall => {
                    return Ok((vec![], keys.len()))
                }
                Settle::Rest { .. } => None,
                Settle::Drop { pushed: true, .. } => Some("prop_physics"),
                Settle::Drop { .. } => Some("prop_static"),
            };
            let mut matrix = [0.0; 12];
            [0, 5, 10].iter().for_each(|i| matrix[*i] = 1.0);
            matrix[11] = -10.0;
            let class = class.map(String::from);
            let one = |key: &u32| edit::Step {
                key: *key,
                matrix,
                class: class.clone(),
            };
            Ok((keys.iter().map(one).collect(), 0))
        }),
    }
}

fn call(at: &[Vec3]) -> Call {
    Call {
        at: at.to_vec(),
        material: "dev/one".into(),
        ..Default::default()
    }
}

fn go(code: &str, map: &Document, call: &Call) -> Outcome {
    let out = run(code, map, call, game(), false).unwrap_or_else(|p| panic!("{p}\n{code}"));
    // What the file says is what counts, so read it back.
    let again = Document::parse(&out.applied.map.to_bytes()).unwrap();
    assert!(scene::build(&again).items.iter().all(|i| !i.broken));
    out
}

fn build(body: &str) -> String {
    format!("function build(at, s)\n{body}\nend")
}

fn wrong(code: &str, call: &Call) -> String {
    match run(code, &edit::new_map(), call, game(), false) {
        Err(p) => p.to_string(),
        Ok(_) => panic!("this should not work: {code}"),
    }
}

const HERE: [Vec3; 1] = [[0.0; 3]];

fn floor() -> Document {
    let block = edit::Command::AddBlock {
        low: [-1024.0, -1024.0, -16.0],
        high: [1024.0, 1024.0, 0.0],
        material: "dev/floor".into(),
    };
    edit::apply(&edit::new_map(), &block).unwrap().map
}

fn code(name: &str) -> &'static str {
    BUILT_IN.iter().find(|b| b.0 == name).unwrap().1
}

#[test]
fn a_staircase_is_one_change() {
    let map = floor();
    let before = map.to_bytes();
    let out = go(code("spiral_stairs"), &map, &call(&[[64.0, 0.0, 0.0]]));
    assert_eq!((out.brushes, out.entities, out.changed), (21, 0, 0));
    // The map it was given is untouched, so undo is simply going back to it.
    assert_eq!(map.to_bytes(), before);
    // All of it is one thing to select.
    let picked = out.applied.select.unwrap();
    assert_eq!(picked.len(), 1);
    let stairs = out.applied.map.find(picked[0]).unwrap();
    assert_eq!(stairs.get("classname").unwrap(), "func_detail");
    assert_eq!(stairs.blocks("solid").count(), 21);
}

#[test]
fn ready_made_scripts_work_at_every_end_of_their_sliders() {
    let map = floor();
    for (name, code) in BUILT_IN.into_iter().chain([("new", NEW)]) {
        let tool = read(code).unwrap_or_else(|p| panic!("{name}: {p}"));
        assert!(!tool.about.is_empty());
        let mut values = HashMap::new();
        if name == "swap_textures" {
            values.insert("Change this".to_string(), json!("dev/floor"));
            values.insert("Into this".to_string(), json!("a/b"));
        }
        let sent = serde_json::to_value(&tool.settings).unwrap();
        for s in sent.as_array().unwrap() {
            let ends = match s["kind"].as_str().unwrap() {
                "number" => vec![s["low"].clone(), s["high"].clone(), s["default"].clone()],
                "check" => vec![json!(true), json!(false)],
                _ => continue,
            };
            for end in ends {
                let mut call = call(&[[0.0; 3], [512.0, 200.0, 0.0]]);
                call.values = values.clone();
                call.values
                    .insert(s["name"].as_str().unwrap().into(), end.clone());
                let start = Instant::now();
                let out = go(code, &map, &call);
                assert!(
                    start.elapsed().as_secs_f64() < 2.0,
                    "{name} {s} {end} is slow"
                );
                assert!(
                    out.brushes + out.entities + out.changed > 0,
                    "{name} {s} {end}"
                );
            }
        }
    }
}

#[test]
fn scripts_cannot_reach_anything_but_the_map() {
    for name in [
        "io",
        "os",
        "require",
        "loadstring",
        "load",
        "dofile",
        "package",
        "debug",
        "getfenv",
        "setfenv",
        "newproxy",
        "collectgarbage",
    ] {
        go(
            &build(&format!("assert({name} == nil, '{name}')")),
            &floor(),
            &call(&HERE),
        );
    }
    // What is left cannot be changed for good either.
    assert!(wrong(&build("string.rep = nil"), &call(&HERE)).contains("Line 2"));
}

#[test]
fn stops_scripts_that_never_end_or_eat_memory() {
    let start = Instant::now();
    std::thread::scope(|all| {
        for body in [
            "while true do end",
            "while true do pcall(function() while true do end end) end",
            "string.find(string.rep('a', 60), string.rep('a*', 30) .. 'b')",
        ] {
            all.spawn(move || {
                let text = wrong(&build(body), &call(&HERE));
                assert!(text.contains("too long"), "{body}");
            });
        }
        all.spawn(|| {
            let text = read("while true do end").unwrap_err().text;
            assert!(text.contains("too long"));
        });
    });
    assert!(start.elapsed().as_secs() < 10);
    let big = "local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1e6) .. i end";
    assert!(wrong(&build(big), &call(&HERE)).contains("memory"));
    let many = "for i = 1, 1e6 do map.block { from = at, to = at + vec(8, 8, 8) } end";
    let text = wrong(&build(many), &call(&HERE));
    assert!(
        text.contains("at once") || text.contains("too long"),
        "{text}"
    );
}

#[test]
fn says_which_line_is_wrong() {
    let here = call(&HERE);
    let cases = [
        ("local a = = 1", "Line 2: "),
        ("\n\nlocal a = nil + 1", "Line 4: "),
        ("\nmap.blok {}", "Line 3: There is no map.blok."),
        ("map.block { from = at }", "Line 2: map.block needs to."),
        (
            "map.block { from = at, to = at, colour = 1 }",
            "Line 2: map.block has no colour.",
        ),
        (
            "map.block { from = at, to = at }",
            "Line 2: Make the block a bit bigger.",
        ),
        (
            "print(s.Steps)",
            "Line 2: There is no setting called Steps.",
        ),
        ("error('Pick one first.', 0)", "Pick one first."),
        (
            "\npcall(function() map.block { from = at, to = at } end)",
            "Make the block",
        ),
    ];
    for (body, says) in cases {
        let text = wrong(&build(body), &here);
        assert!(text.starts_with(says), "{body} says {text}");
    }
    assert!(read("local x = 1").unwrap_err().text.contains("build"));
    assert!(read("map.block {}\nfunction build() end")
        .unwrap_err()
        .to_string()
        .starts_with("Line 1"));
    assert!(wrong(NEW, &call(&[])).contains("Click"));
}

#[test]
fn reads_what_a_script_says_about_itself() {
    let tool = read(
        "tool { name = 'A', place = 'line' }
        setting.number('Tall', 10, 0, 20)
        setting.choice('Kind', { 'x', 'y' })
        function build() end",
    )
    .unwrap();
    assert_eq!((tool.name.as_str(), tool.place), ("A", Place::Line));
    let names: Vec<&str> = tool
        .settings
        .iter()
        .map(|s: &Setting| s.name.as_str())
        .collect();
    assert_eq!(names, ["Tall", "Kind"]);
    for bad in [
        "setting.number('A', 5, 9, 1)",
        "setting.check('A') setting.check('A')",
        "tool { nme = 'x' }",
        "tool { place = 'moon' }",
        "setting.nuber('A', 1)",
    ] {
        assert!(
            read(&format!("{bad}\nfunction build() end")).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn odd_values_become_the_start_value() {
    let code =
        "setting.number('N', 5, 1, 9) setting.choice('C', {'x', 'y'}) setting.check('B', true)
        function build(at, s) print(s.N, s.C, s.B) end";
    let mut c = call(&HERE);
    for (n, k, b, says) in [
        (json!(700), json!("y"), json!(false), "9  y  false"),
        (json!("text"), json!("z"), json!(3), "5  x  true"),
    ] {
        c.values = [("N", n), ("C", k), ("B", b)]
            .map(|(k, v)| (k.to_string(), v))
            .into();
        assert_eq!(go(code, &floor(), &c).log, [says]);
    }
}

#[test]
fn changes_and_looks_at_things() {
    let body = "
        local a = map.block { from = at, to = at + vec(64, 32, 16), texture = 'x/y' }
        assert(a.size == vec(64, 32, 16)) assert(a.texture == 'x/y') assert(a.class == 'block')
        map.move(a, vec(0.1, 0, 100))
        assert(math.abs(a.low.x - 0.1) < 0.001 and a.low.z == 100)
        local b = map.copy(a, vec(100, 0, 0))[1]
        map.turn(b, 90)
        assert(math.abs(b.size.x - 32) < 0.01, tostring(b.size))
        map.paint(b, 'new/one')
        assert(b.texture == 'new/one')
        map.remove(a)
        assert(#map.made() == 1 and map.made()[1] == b)
        local door = map.tie('func_door', b)
        map.set(door, { targetname = 'Front', speed = 200, spawnflags = true })
        assert(map.find('front')[1] == door and door:get('speed') == '200')
        assert(#map.find('func_door') == 1 and door.name == 'Front')
        local light = map.entity { class = 'light', at = vec(1, 2, 3), values = { _light = '255 255 255 \"200' } }
        assert(light.at == vec(1, 2, 3))
        local p = map.prop { model = 'models/crate.mdl', at = vec(0, 0, 0), pushed = true, turn = 45 }
        assert(p.class == 'prop_physics' and p.at.z == 20 and p:get('angles') == '0 45 0')
        assert(#map.selected() == 0 and #map.all() == 4)
        assert(map.ground(vec(5, 5, 50)).z == 0 and map.ground(vec(5000, 5, 50)) == nil)
        assert(map.swap('NEW/one', 'z/z') == 1)";
    let out = go(&build(body), &floor(), &call(&HERE));
    assert_eq!((out.brushes, out.entities, out.changed), (1, 2, 0));
    assert_eq!(out.applied.select.unwrap().len(), 3);
}

#[test]
fn the_same_script_gives_the_same_result() {
    let c = call(&[[0.0; 3], [512.0, 512.0, 0.0]]);
    let look = || {
        let out = go(code("scatter_props"), &floor(), &c);
        let items = scene::build(&out.applied.map).items;
        let spots: Vec<_> = items.iter().map(|i| (i.origin, i.angles)).collect();
        format!("{spots:?}")
    };
    assert_eq!(look(), look());
}

#[test]
fn a_fence_follows_the_ground() {
    let ramp = edit::Command::Ramp {
        low: [0.0, -100.0, 0.0],
        high: [512.0, 100.0, 40.0],
        up: edit::Way {
            axis: 0,
            back: false,
        },
        material: "dev/one".into(),
    };
    let map = edit::apply(&floor(), &ramp).unwrap().map;
    let out = go(code("fence"), &map, &call(&[[0.0; 3], [512.0, 0.0, 0.0]]));
    let scene = scene::build_only(&out.applied.map, &out.applied.changed);
    let top = scene.items.iter().map(|i| i.high[2]).fold(0.0, f64::max);
    assert!((top - 104.0).abs() < 0.1, "{top}");
}

/// Uses maps from `local-maps`, so it does nothing without them.
#[test]
fn scripts_are_quick_on_real_maps() {
    let maps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-maps");
    let Ok(dir) = std::fs::read_dir(maps) else {
        return;
    };
    for path in dir.map(|e| e.unwrap().path()) {
        let map = Document::parse(&std::fs::read(&path).unwrap()).unwrap();
        for name in ["spiral_stairs", "fence", "scatter_props"] {
            let start = Instant::now();
            let done = run(
                code(name),
                &map,
                &call(&[[0.0; 3], [900.0, 400.0, 0.0]]),
                game(),
                false,
            );
            let took = start.elapsed();
            assert!(
                done.is_ok() && took.as_secs() < 3,
                "{path:?} {name} {took:?}"
            );
            println!("{:?} {name}: {took:?}", path.file_name().unwrap());
        }
    }
}

#[test]
fn rooms_get_doorways_and_different_floors() {
    let body = r#"
  local a = map.room { from = vec(0, 0, 0), to = vec(256, 256, 160), texture = "wall" }
  map.room { from = vec(256, 0, 0), to = vec(512, 256, 160), texture = "wall" }
  map.paint(a, "floor", "top")
  map.hole { from = vec(230, 100, 16), to = vec(280, 148, 120) }"#;
    let out = go(&build(body), &edit::new_map(), &call(&HERE));
    let s = scene::build(&out.applied.map);
    // Two of twelve walls became three parts each.
    assert_eq!(s.items.len(), 16);
    let floor = s.materials.iter().position(|m| m == "floor").unwrap();
    let up = s.faces.as_chunks::<4>().0.iter().filter(|f| {
        let first = s.indices[f[1] as usize] as usize * 9;
        s.items[f[0] as usize].materials.contains(&floor) && s.vertices[first + 5] > 0.9
    });
    assert!(up.count() > 0);
    let bad = wrong(
        &build("map.paint(map.block { from = at, to = vec(9, 9, 9) }, 'a', 'left')"),
        &call(&HERE),
    );
    assert!(bad.contains("top, bottom"), "{bad}");
}

#[test]
fn a_texture_can_cover_a_door_exactly_once() {
    for (texture, start) in [("wood/door", 0.0), ("wood/door_edge", 64.0)] {
        covers_once(texture, start);
    }
}

fn covers_once(texture: &str, start: f32) {
    let body = r#"
  local door = map.block { from = vec(100, 33, 17), to = vec(156, 41, 123), texture = "wood/door" }
  map.fit(door, "-y")"#;
    let body = body.replace("wood/door", texture);
    let out = go(&build(&body), &edit::new_map(), &call(&HERE));
    let s = scene::build(&out.applied.map);
    let face = s
        .faces
        .as_chunks::<4>()
        .0
        .iter()
        .find(|f| s.vertices[s.indices[f[1] as usize] as usize * 9 + 4] < -0.9);
    let face = face.unwrap();
    let points = &s.indices[face[1] as usize..(face[1] + face[2]) as usize];
    for (n, start, size) in [(6, 0.0, 256.0), (7, start, 512.0 - start)] {
        let all = points.iter().map(|i| s.vertices[*i as usize * 9 + n]);
        let (low, high) = all.fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b), a.1.max(b)));
        assert!(
            (high - low - size).abs() < 0.5 && (low - start).abs() < 0.5,
            "{low} {high}"
        );
    }
    let bad = wrong(
        &build("map.fit(map.block { from = at, to = vec(9, 9, 9), texture = 'odd' })"),
        &call(&HERE),
    );
    assert!(bad.contains("size of odd"), "{bad}");
}

#[test]
fn a_part_of_a_texture_goes_on_a_side() {
    let body = "map.fit(map.block { from = at, to = at + vec(64, 8, 128), texture = 'wall' }, '-y', 'window')";
    let out = go(&build(body), &edit::new_map(), &call(&HERE));
    let s = scene::build(&out.applied.map);
    let all = s.vertices.as_chunks::<9>().0.iter();
    let front: Vec<_> = all.filter(|v| v[4] < -0.9).collect();
    assert!(!front.is_empty());
    for v in front {
        let [u, w] = [v[6].round() as i64, v[7].round() as i64];
        assert!([64, 192].contains(&u) && [32, 288].contains(&w), "{u} {w}");
    }
    let bad = wrong(&build(&body.replace("'window'", "'door'")), &call(&HERE));
    assert!(bad.contains("It has \"Window\""), "{bad}");
    let bad = wrong(&build(&body.replace("'wall'", "'odd'")), &call(&HERE));
    assert!(bad.contains("no marked parts"), "{bad}");
}

#[test]
fn a_filter_that_would_be_ignored_is_refused() {
    let bad = wrong(
        &build("map.remove(map.all({ class = 'light' }))"),
        &call(&HERE),
    );
    assert!(
        bad.contains("map.all takes nothing") && bad.contains("map.find"),
        "{bad}"
    );
    let bad = wrong(&build("map.detail(map.made(), 1)"), &call(&HERE));
    assert!(bad.contains("map.detail takes at most 1, not 2"), "{bad}");
}

#[test]
fn props_come_to_rest() {
    let make = "local p = map.prop { model = 'models/crate.mdl', at = at + up * 100 }\n";
    let body = "assert(map.rest(p) == 0 and p.at.z == 110) assert(map.rest(p, 'wall') == 1)";
    go(&build(&format!("{make}{body}")), &floor(), &call(&HERE));
    let body = "map.drop(p) assert(p.class == 'prop_static')
        map.drop({p}, { pushed = true, push = 20 }) assert(p.class == 'prop_physics')";
    go(&build(&format!("{make}{body}")), &floor(), &call(&HERE));
    let bad = wrong(&build(&format!("{make}map.rest(p, 'left')")), &call(&HERE));
    assert!(bad.contains("nearest"), "{bad}");
    let bad = wrong(
        &build(&format!("{make}map.drop(p, {{ speed = 2 }})")),
        &call(&HERE),
    );
    assert!(bad.contains("no speed"), "{bad}");
}

#[test]
fn links_from_a_script() {
    let code = r#"
        local d = map.tie("func_door", map.block { from = vec(0, 0, 0), to = vec(64, 8, 96) })
        local b = map.tie("func_button", map.block { from = vec(96, 0, 40), to = vec(112, 8, 56) })
        local lamp = map.entity { class = "light", at = vec(0, 64, 96), values = { targetname = "door_1" } }
        map.link { from = b, when = "OnPressed", to = d, does = "Open" }
        map.link { from = b, when = "OnPressed", to = "door_1", does = "TurnOn", wait = 0.5, times = 1 }
        map.link { from = d, when = "OnFullyOpen", to = { d, lamp }, does = "Toggle" }
        assert(d.name == "door_2", d.name)
    "#;
    let done = go(&build(code), &edit::new_map(), &call(&HERE));
    let s = scene::build(&done.applied.map);
    let of = |label: &str| {
        let found = s.items.iter().find(|i| i.label == label);
        found.map(|i| i.outputs.clone()).unwrap_or_default()
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        of("func_button"),
        [
            pair("OnPressed", "door_2,Open,,0,-1"),
            pair("OnPressed", "door_1,TurnOn,,0.5,1")
        ]
    );
    assert_eq!(
        of("func_door"),
        [
            pair("OnFullyOpen", "door_2,Toggle,,0,-1"),
            pair("OnFullyOpen", "door_1,Toggle,,0,-1")
        ]
    );
    let make =
        "local b = map.tie(\"func_button\", map.block { from = vec(0, 0, 0), to = vec(8, 8, 8) }) ";
    for bad in [
        "map.link { from = b, to = b, does = \"Open\" }",
        "map.link { from = b, when = \"OnPressed\", does = \"Open\" }",
        "map.link { from = b, when = \"OnPressed\", to = \"a,b\", does = \"Open\" }",
        "map.link { from = b, when = \"OnPressed\", to = b, does = \"Open\", wait = -1 }",
        "map.link { from = map.block { from = vec(0, 0, 0), to = vec(8, 8, 8) }, when = \"OnPressed\", to = b, does = \"Open\" }",
    ] {
        let code = build(&format!("{make}{bad}"));
        assert!(
            run(&code, &edit::new_map(), &call(&HERE), game(), false).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn land_from_a_script() {
    let code = r#"
        local land = map.land { at = vec(0, 0, 64), shape = "flat", width = 1024 }
        assert(#land == 16)
        map.sculpt { how = "raise", at = vec(0, 0, 64), size = 400, by = 100 }
        local top = map.ground(vec(0, 0, 900)).z
        assert(math.abs(top - 164) < 1, top)
        map.sculpt { how = "lower", at = { vec(300, 300, 64), vec(-300, 300, 64) }, size = 200, by = 40 }
        assert(math.abs(map.ground(vec(-296, 296, 900)).z - 24) < 4)
        map.path { points = { vec(-500, -300, 64), vec(0, -350, 64), vec(500, -300, 64) }, width = 128, dig = 32 }
        assert(math.abs(map.ground(vec(0, -352, 900)).z - 32) < 3)
        map.paint_land { land = land, low = true }
        local b = map.block { from = vec(2000, 0, 0), to = vec(2256, 256, 64) }
        map.terrain(b)
    "#;
    let done = go(&build(code), &edit::new_map(), &call(&HERE));
    let s = scene::build(&done.applied.map);
    assert_eq!(s.items.iter().filter(|i| !i.land.is_empty()).count(), 17);
    for bad in [
        "map.land { shape = \"moon\" }",
        "map.land { width = 99999 }",
        "map.sculpt { how = \"raise\", at = vec(0, 0, 0), size = 100 }",
        "map.sculpt { how = \"smooth\", at = vec(0, 0, 0), size = 100 }",
        "map.path { points = vec(0, 0, 0) }",
    ] {
        assert!(
            run(bad, &edit::new_map(), &call(&[]), game(), false).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_script_of_somebody_else_puts_no_code_in_the_game() {
    let text = "world\n{\n\"classname\" \"worldspawn\"\n}\nentity\n{\n\"classname\" \"lua_run\"\n\"origin\" \"0 0 0\"\n\"Code\" \"print(1)\"\n}\n";
    let map = Document::parse(text.as_bytes()).unwrap();
    let go = |body: &str, borrowed: bool| {
        let code = format!("tool {{ place = \"point\" }}\nfunction build(at, s)\n{body}\nend");
        run(&code, &map, &call(&[[0.0; 3]]), game(), borrowed).map(|_| ())
    };
    let bad = [
        "map.entity { class = \"lua_run\", at = at }",
        "map.entity { class = \"LUA_Run\", at = at, values = { Code = \"x\" } }",
        "map.entity { class = \"point_ServerCommand\", at = at }",
        "map.entity { class = \"point_clientcommand\", at = at }",
        // Through something harmless, which tells the one that is in the map already.
        "map.entity { class = \"logic_auto\", at = at, values = { a = \"x,AddOutput,OnUser1 y:RunPassedCode:z\" } }",
        "local e = map.entity { class = \"light\", at = at } map.set(e, { classname = \"lua_run\" })",
    ];
    for body in bad {
        let said = go(body, true).expect_err(body).text;
        assert!(said.contains("other people"), "{body}: {said}");
        // Your own script may.
        go(body, false).unwrap_or_else(|p| panic!("{body}: {p}"));
    }
    go("map.entity { class = \"light\", at = at }", true).unwrap();
    // What you put there yourself may be moved.
    go("map.move(map.find(\"lua_run\"), vec(0, 0, 8))", true).unwrap();
}
