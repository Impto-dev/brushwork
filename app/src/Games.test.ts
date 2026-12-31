import { expect, it } from "vitest";
import { ALL, count, inPart } from "./Games";
import { readList } from "./map";

const text = [
  JSON.stringify([
    { id: "gmod", name: "Garry's Mod", short: "" },
    { id: "workshop", name: "Workshop addons", short: "" },
    { id: "game tf", name: "Team Fortress 2", short: "TF2" },
  ]),
  "0 props_c17/chair",
  "0 loose",
  "2 props farm/hay bale",
  "2 props farm/fence",
  "1 props_c17/mine",
].join("\n");

it("knows where everything comes from", () => {
  const list = readList(text);
  expect(list.names).toHaveLength(5);
  expect(list.from.get("props farm/hay bale")?.short).toBe("TF2");
  const sources = count(list, list.names);
  // The game itself, then other games, then the rest.
  expect(sources.map((s) => [s.id, s.count])).toEqual([["gmod", 2], ["game tf", 2], ["workshop", 1]]);
  expect(sources[0].folders).toEqual([[".", 1], [".props_c17", 1]]);
  // A source with nothing left in it is not worth a line.
  expect(count(list, ["loose"]).map((s) => s.id)).toEqual(["gmod"]);
});

it("shows one game or one folder", () => {
  const list = readList(text);
  const show = (source: string, folder = "") => list.names.filter(inPart(list, { source, folder }));
  expect(list.names.filter(inPart(list, ALL))).toHaveLength(5);
  expect(show("game tf")).toEqual(["props farm/hay bale", "props farm/fence"]);
  expect(show("gmod", ".props_c17")).toEqual(["props_c17/chair"]);
  expect(show("gmod", ".")).toEqual(["loose"]);
});

it("reads a list with nothing in it", () => {
  expect(readList("[]").names).toEqual([]);
});
