//! What GMod's compilers say when a map goes over a limit. The words come from the programs themselves.

use build::check::{Level, Problem};
use build::log;
use vmf::Document;

fn read(text: &str) -> Vec<Problem> {
    let map =
        Document::parse(b"world\n{\n\"id\" \"1\"\n\"classname\" \"worldspawn\"\n}\n").unwrap();
    let mut out = Vec::new();
    log::read(text, &scene::build(&map), &mut out);
    out
}

#[test]
fn every_limit_has_its_own_words() {
    let stop = [
        (
            "The map overflows the max portal count (37142 of max 32768)!",
            "small spaces",
        ),
        (
            "Too many unique verts, max = 65536 (map has too much brush geometry)",
            "corners",
        ),
        (
            "Map has too many texinfos (has 16385, can have at most 16384)",
            "placed in too many ways",
        ),
        (
            "Too many unique texture mappings, max = 8192",
            "different textures",
        ),
        ("Too many unique textures, max 8192", "different textures"),
        (
            "Too many brush models in map, max = 4096",
            "made of brushes",
        ),
        ("Brush 46: num_entities == MAX_MAP_ENTITIES", "entities"),
        (
            "Brush 114706: ParseDispInfoChunk: nummapdispinfo > MAX_MAP_DISPINFO",
            "terrain",
        ),
        (
            "Map is split into 1030 unique areas which is too many (max = 1024)",
            "Areaportals",
        ),
        (
            "MAX_MAP_PORTALVERTS (probably a broken areaportal near 1.0 2.0 3.0",
            "areaportal",
        ),
        (
            "Too many switched lights (error at light l96), max = 96",
            "switched",
        ),
        (
            "Overlay touching too many faces (touching 70, max 64)",
            "overlay",
        ),
        ("Too Many Overlays!", "overlays"),
        // Without words of their own.
        (
            "Too many faces in map, max = 65536",
            "too big or too detailed",
        ),
        ("MAX_MAP_PLANES", "too big or too detailed"),
        (
            "Brush 458750: nummapbrushes == MAX_MAP_BRUSHES",
            "too big or too detailed",
        ),
    ];
    let warn = [
        (
            "WARNING: Too many light styles on a face at (1.0, 2.0, 3.0)",
            "changing lights",
        ),
        (
            "Error! Too many detail props on this map. 12 were not emitted!",
            "grass",
        ),
    ];
    let all = stop
        .iter()
        .map(|l| (Level::Stop, l))
        .chain(warn.iter().map(|l| (Level::Warn, l)));
    for (level, (line, title)) in all {
        let out = read(line);
        assert_eq!(out.len(), 1, "{line}");
        assert_eq!(out[0].level, level, "{line}");
        assert!(out[0].title.contains(title), "{line}: {}", out[0].title);
        assert!(out[0].help.contains(line), "{line}: {}", out[0].help);
    }
}
