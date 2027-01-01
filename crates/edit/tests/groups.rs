use edit::{apply, groups, Command};
use std::collections::HashSet;
use vmf::Document;

/// A wall and a lamp that Hammer hid, both in a group inside a group.
const HAMMER: &str = r#"visgroups
{
	visgroup
	{
		"name" "House"
		"visgroupid" "5"
		"color" "65 45 0"
		visgroup
		{
			"name" "Lamps"
			"visgroupid" "8"
			"color" "1 2 3"
		}
	}
}
world
{
	"id" "1"
	"classname" "worldspawn"
	hidden
	{
		solid
		{
			"id" "2"
			editor
			{
				"color" "0 1 2"
				"visgroupid" "5"
				"visgroupshown" "0"
				"visgroupautoshown" "1"
			}
		}
	}
}
hidden
{
	entity
	{
		"id" "3"
		"classname" "light"
		"origin" "0 0 0"
		editor
		{
			"visgroupid" "8"
			"visgroupshown" "0"
		}
	}
}
entity
{
	"id" "4"
	"classname" "light"
	"origin" "0 0 64"
}
"#;

fn run(map: &Document, c: Command) -> Document {
    let done = apply(map, &c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    // What the file says is what counts.
    assert_eq!(
        Document::parse(&done.map.to_bytes()).unwrap().counts(),
        done.map.counts()
    );
    done.map
}

fn hide(map: &Document, keys: &[u32], hide: bool) -> Document {
    let keys = keys.to_vec();
    run(map, Command::Hide { keys, hide })
}

fn key(map: &Document, id: &str) -> u32 {
    let items = scene::build(map).items;
    items.iter().find(|i| i.id == id).unwrap().key
}

/// Hidden, left out of the game, and groups.
fn state(map: &Document, id: &str) -> (bool, bool, Vec<u32>) {
    let items = scene::build(map).items;
    let i = items.iter().find(|i| i.id == id).unwrap();
    (i.hidden, i.skipped, i.groups.clone())
}

fn built(map: &Document) -> HashSet<String> {
    let items = scene::build(&map.as_built()).items;
    let there = items.into_iter().filter(|i| !i.hidden);
    there.map(|i| i.id).collect()
}

fn ids(list: &[&str]) -> HashSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn block(map: &Document, low: f64) -> (Document, u32) {
    let c = Command::AddBlock {
        low: [low, 0.0, 0.0],
        high: [low + 64.0, 64.0, 64.0],
        material: "a".into(),
    };
    let done = apply(map, &c).unwrap();
    (done.map, done.select.unwrap()[0])
}

#[test]
fn hammers_groups_are_read() {
    let map = Document::parse(HAMMER.as_bytes()).unwrap();
    let all = groups(&map);
    let short: Vec<_> = all.iter().map(|g| (g.id, &*g.name, g.parent)).collect();
    assert_eq!(short, [(5, "House", None), (8, "Lamps", Some(5))]);
    assert_eq!(all[0].color, "65 45 0");
    assert_eq!(state(&map, "2"), (true, true, vec![5]));
    assert_eq!(state(&map, "3"), (true, true, vec![8]));
}

#[test]
fn what_hammer_hid_stays_out_until_it_is_shown() {
    let map = Document::parse(HAMMER.as_bytes()).unwrap();
    assert_eq!(built(&map), ids(&["4"]));
    let both = [key(&map, "2"), key(&map, "3")];
    let shown = hide(&map, &both, false);
    assert_eq!(built(&shown), ids(&["2", "3", "4"]));
    let text = String::from_utf8(shown.to_bytes()).unwrap();
    assert!(!text.contains("hidden") && !text.contains("\"visgroupshown\" \"0\""));
    // Hidden here it is only out of sight, also after saving and opening.
    let hidden = hide(&shown, &both, true);
    let again = Document::parse(&hidden.to_bytes()).unwrap();
    assert_eq!(state(&again, "2"), (true, false, vec![5]));
    assert_eq!(state(&again, "3"), (true, false, vec![8]));
    assert_eq!(built(&again), ids(&["2", "3", "4"]));
    let out = run(&again, Command::LeaveHidden { on: true });
    let out = Document::parse(&out.to_bytes()).unwrap();
    assert_eq!(built(&out), ids(&["4"]));
    assert!(state(&out, "2").1);
    let back = run(&out, Command::LeaveHidden { on: false });
    assert_eq!(back.to_bytes(), again.to_bytes());
}

#[test]
fn hiding_twice_and_showing_twice_is_fine() {
    let (map, a) = block(&edit::new_map(), 0.0);
    let (map, b) = block(&map, 128.0);
    let one = hide(&map, &[a], true);
    assert_eq!(hide(&one, &[a], true).to_bytes(), one.to_bytes());
    let both = hide(&one, &[a, b], true);
    let back = hide(&both, &[a, b], false);
    assert_eq!(hide(&back, &[a, b], false).to_bytes(), back.to_bytes());
    assert_eq!(
        scene::build(&back)
            .items
            .iter()
            .filter(|i| i.hidden)
            .count(),
        0
    );
    assert_eq!(back.counts(), map.counts());
    let gone = Command::Hide {
        keys: vec![0],
        hide: true,
    };
    assert!(apply(&map, &gone).is_err());
}

#[test]
fn changing_hidden_things_never_loses_them() {
    let (map, a) = block(&edit::new_map(), 0.0);
    let map = run(
        &map,
        Command::AddGroup {
            name: "Walls".into(),
            keys: vec![a],
            parent: None,
        },
    );
    let id = groups(&map)[0].id;
    let map = hide(&map, &[a], true);
    let cut = run(
        &map,
        Command::Cut {
            keys: vec![a],
            point: [32.0; 3],
            normal: [1.0, 0.0, 0.0],
        },
    );
    let items = scene::build(&cut).items;
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|i| i.hidden && !i.skipped && i.groups == [id]));
    // A copy can be seen, and is in the same group.
    let copy = Command::Duplicate {
        keys: vec![a],
        by: [0.0, 0.0, 128.0],
    };
    let done = apply(&map, &copy).unwrap();
    let new = done.select.unwrap()[0];
    let items = scene::build(&done.map).items;
    let new = items.iter().find(|i| i.key == new).unwrap();
    assert!(!new.hidden && new.groups == [id]);
    // A door made of it is in the group too, and so is the brush it becomes again.
    let tie = Command::Tie {
        keys: vec![a],
        class: "func_door".into(),
    };
    let done = apply(&map, &tie).unwrap();
    let door = done.select.unwrap()[0];
    let items = scene::build(&done.map).items;
    assert!(items.iter().all(|i| !i.hidden));
    assert_eq!(items[0].groups, [id]);
    assert!(items[1].groups.is_empty());
    let hidden = hide(&done.map, &[items[1].key], true);
    assert!(scene::build(&hidden)
        .items
        .iter()
        .all(|i| i.hidden && !i.skipped));
    let plain = run(&hidden, Command::Untie { keys: vec![door] });
    let items = scene::build(&plain).items;
    assert!(items.len() == 1 && !items[0].hidden && items[0].groups == [id]);
}

#[test]
fn groups_can_be_made_moved_and_removed() {
    let map = Document::parse(HAMMER.as_bytes()).unwrap();
    let lamp = key(&map, "4");
    let add = |parent| Command::AddGroup {
        name: " Yard ".into(),
        keys: vec![lamp],
        parent,
    };
    let map = run(&map, add(Some(8)));
    let all = groups(&map);
    assert_eq!(
        (all[2].id, all[2].parent, &*all[2].name),
        (9, Some(8), "Yard")
    );
    assert_eq!(state(&map, "4").2, [9]);

    let more = run(&map, add(None));
    let all = groups(&more);
    assert_ne!(all[2].color, all[3].color);
    assert_eq!(state(&more, "4").2, [9, 10], "it stays in the other one");

    let put = |group, also| Command::PutInGroup {
        keys: vec![lamp],
        group,
        also,
    };
    assert_eq!(state(&run(&map, put(Some(5), true)), "4").2, [5, 9]);
    assert_eq!(state(&run(&map, put(Some(5), false)), "4").2, [5]);
    assert!(state(&run(&map, put(None, false)), "4").2.is_empty());
    assert!(apply(&map, &put(Some(77), false)).is_err());

    let to = |group, parent| Command::MoveGroup { group, parent };
    assert!(apply(&map, &to(5, Some(9))).is_err(), "inside itself");
    assert!(apply(&map, &to(5, Some(5))).is_err());
    let out = groups(&run(&map, to(8, None)));
    let short: Vec<_> = out.iter().map(|g| (g.id, g.parent)).collect();
    assert_eq!(short, [(5, None), (8, None), (9, Some(8))]);

    let less = run(&map, Command::RemoveGroup { group: 8 });
    let short: Vec<_> = groups(&less).iter().map(|g| (g.id, g.parent)).collect();
    assert_eq!(short, [(5, None), (9, Some(5))]);
    assert!(state(&less, "3").2.is_empty(), "it stays in the map");

    let name = |name: &str, color: &str| Command::ChangeGroup {
        group: 9,
        name: Some(name.into()),
        color: Some(color.into()),
    };
    let new = groups(&run(&map, name("Garden", "9 8 7")));
    assert_eq!((&*new[2].name, &*new[2].color), ("Garden", "9 8 7"));
    assert!(apply(&map, &name(" ", "9 8 7")).is_err());
    assert!(apply(&map, &name("Garden", "red")).is_err());
}
