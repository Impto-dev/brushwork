import { expect, test } from "vitest";
import type { MapData } from "./map";
import { ago, allAs, cardOf, counted, inParts, isModelFile, metres, sameSettings, SETTINGS, shortName, tall, type Card, type ModelFile, type Own } from "./models";

const card = (name: string, blocks = 0): Card => ({ name, file: `C:/x/${name}.blend`, settings: SETTINGS, made: { blocks: Array(blocks).fill(0), ladders: [], prop: true, triangles: 1, size: [1, 1, 1], notes: [] }, time: 0, follow: true, older: false, changes: [] });
const own: Own = { home: "brushwork/abc234", cards: [card("tower", 2), card("crate")] };
/** Two objects of one triangle each. */
const file: ModelFile = {
  file: "C:/x/My tower.blend",
  objects: [
    { name: "A", triangles: 1, start: 0, groups: [[0, 0, 3]] },
    { name: "B", triangles: 1, start: 3, groups: [[0, 3, 3]] },
  ],
  paints: [],
  notes: [],
  card: null,
  fresh: false,
  numbers: new Float32Array([[0, 0, 0], [1, 0, 0], [0, 2, 3], [0, 0, 0], [1, 0, 0], [0, 0, -7]].flatMap((p) => [...p, 0, 0, 1, 0, 0])),
};

test("knows models in the map", () => {
  expect(cardOf(own, "models/brushwork/abc234/crate.mdl")?.name).toBe("crate");
  expect(cardOf(own, "Models\\Brushwork\\abc234\\tower_prop.mdl")?.name).toBe("tower");
  expect(cardOf(own, "models/brushwork/other1/crate.mdl")).toBeNull();
  expect(cardOf({ home: "", cards: [] }, "models//crate.mdl")).toBeNull();
  const items = ["models/brushwork/abc234/crate.mdl", "", "models/brushwork/abc234/crate.mdl", "models/props/a.mdl"].map((model) => ({ model }));
  expect([...counted(own, { items } as MapData)]).toEqual([["crate", 2]]);
  expect(own.cards.map(inParts)).toEqual([true, false]);
});

test("measures only what comes along", () => {
  expect(metres(file, SETTINGS)).toEqual([1, 2, 10]);
  expect(metres(file, { ...SETTINGS, uses: { B: "leave" } })).toEqual([1, 2, 3]);
  expect(metres(file, { ...SETTINGS, upright: true })).toEqual([1, 10, 2]);
  expect(metres(file, { ...SETTINGS, uses: { A: "leave", B: "leave" } })).toEqual([0, 0, 0]);
});

test("says it in words", () => {
  expect(tall(289)).toBe("about 4 players tall");
  expect(tall(110)).toBe("about 1.5 players tall");
  expect(tall(72)).toBe("about as tall as a player");
  expect(ago(1000, 2000)).toBe("just now");
  expect(ago(0, 61_000)).toBe("1 minute ago");
  expect(ago(0, 3 * 86_400_000)).toBe("3 days ago");
  expect(shortName(file.file)).toBe("My tower");
  expect(["a.BLEND", "b.vmf", "c.obj", "blend"].map(isModelFile)).toEqual([true, false, true, false]);
});

test("settings that mean the same are the same", () => {
  expect(allAs(file, "blocks")).toEqual({ A: "blocks", B: "blocks" });
  expect(sameSettings(SETTINGS, { ...SETTINGS, uses: { A: "prop" }, swaps: { x: "" } })).toBe(true);
  expect(sameSettings(SETTINGS, { ...SETTINGS, uses: { A: "climb" } })).toBe(false);
});
