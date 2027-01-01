use std::path::PathBuf;
use vmf::{Counts, Document};

const ROOM: &[u8] = include_bytes!("maps/room.vmf");
const MESSY: &[u8] = include_bytes!("maps/messy.vmf");

#[test]
fn unedited_maps_are_written_back_byte_for_byte() {
    for map in [ROOM, MESSY, b"", b"  // only a comment"] {
        assert_eq!(Document::parse(map).unwrap().to_bytes(), map);
    }
}

#[test]
fn reads_values_and_counts() {
    let room = Document::parse(ROOM).unwrap();
    assert_eq!(
        room.counts(),
        Counts {
            brushes: 6,
            entities: 3
        }
    );
    let world = room.blocks("world").next().unwrap();
    assert_eq!(world.get("SkyName").as_deref(), Some("sky_day01_01"));
}

#[test]
fn counts_hidden_things_and_keeps_backslashes() {
    let map = Document::parse(MESSY).unwrap();
    assert_eq!(
        map.counts(),
        Counts {
            brushes: 2,
            entities: 2
        }
    );
    let world = map.blocks("world").next().unwrap();
    assert!(world.get("message").unwrap().ends_with("C:\\maps\\"));
}

#[test]
fn broken_files_give_a_line_number_instead_of_a_crash() {
    for (text, line) in [
        ("world\n{\n", 3),
        ("world\n{\n}\n}\n", 4),
        ("world\n{\n\"id\" \"1\n}", 3),
        ("{ }", 1),
        ("world { \"id\" }", 1),
        ("world", 1),
    ] {
        assert_eq!(
            Document::parse(text.as_bytes()).unwrap_err().line,
            line,
            "{text:?}"
        );
    }
    let deep = "a{".repeat(100_000);
    assert!(Document::parse(deep.as_bytes()).is_err());
}

/// Cutting a file anywhere must give an error or a clean result, never a panic.
#[test]
fn survives_a_file_cut_at_any_byte() {
    for map in [&ROOM[..1500], MESSY] {
        for end in 0..map.len() {
            if let Ok(doc) = Document::parse(&map[..end]) {
                assert_eq!(doc.to_bytes(), &map[..end]);
            }
        }
    }
}

/// Real maps are not ours to share, so they live in `local-maps/`, which git ignores.
#[test]
fn local_maps_are_written_back_byte_for_byte() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-maps");
    let Ok(entries) = std::fs::read_dir(dir) else {
        println!("no local-maps folder, skipped");
        return;
    };
    for path in entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "vmf"))
    {
        let data = std::fs::read(&path).unwrap();
        let doc = Document::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(doc.to_bytes() == data, "{} changed", path.display());
        println!("{}: {:?}", path.display(), doc.counts());
    }
}

#[test]
fn many_blocks_go_at_once() {
    let text = b"world\n{\nsolid\n{\n\"id\" \"1\"\n}\nhidden\n{\nsolid\n{\n\"id\" \"2\"\n}\n}\n}\nentity\n{\n\"classname\" \"light\"\n}\n";
    let mut map = Document::parse(text).unwrap();
    let world = map.blocks("world").next().unwrap();
    let hidden = world.blocks("hidden").next().unwrap();
    let keys = [
        hidden.blocks("solid").next().unwrap().key(),
        map.blocks("entity").next().unwrap().key(),
    ];
    let whole = map.clone();
    map.remove_all(&keys.into());
    let left = String::from_utf8(map.to_bytes()).unwrap();
    assert!(left.contains("\"1\"") && !left.contains("\"2\"") && !left.contains("light"));
    // The copy somebody else has stays as it was.
    assert_eq!(whole.to_bytes(), text);
}
