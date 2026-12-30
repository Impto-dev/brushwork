import { describe, expect, it } from "vitest";
import { isTool, readMap, readMaterial, readModel, type Item } from "./map";
import { outline } from "./outline";

function reply(head: unknown, data: Uint8Array = new Uint8Array()): ArrayBuffer {
  let json = JSON.stringify(head);
  while (json.length % 4) json += " ";
  const out = new Uint8Array(4 + json.length + data.length);
  new DataView(out.buffer).setUint32(0, json.length, true);
  out.set(new TextEncoder().encode(json), 4);
  out.set(data, 4 + json.length);
  return out.buffer;
}

describe("replies from the Rust side", () => {
  it("puts each list where it belongs", () => {
    const data = new Uint8Array(20);
    new Float32Array(data.buffer, 0, 2).set([1.5, 2.5]);
    new Uint32Array(data.buffer, 8, 2).set([7, 8]);
    new Float32Array(data.buffer, 16, 1).set([9]);
    const map = readMap(reply({ path: "a", scene: { items: [], materials: [], batches: [] }, lengths: [2, 1, 1, 1] }, data));
    expect([...map.vertices, ...map.indices, ...map.faces, ...map.edges]).toEqual([1.5, 2.5, 7, 8, 9]);
  });
  it("reads texture sizes, and nothing for missing files", () => {
    const map = { width: 4, height: 4, format: "dxt1", mips: [[4, 4, 0, 8], [2, 2, 8, 8]] };
    const m = readMaterial(reply({ map, map2: null }, Uint8Array.from({ length: 16 }, (_, i) => i)))!;
    expect(m.map!.mips[1].data[0]).toBe(8);
    expect(m.map2).toBeNull();
    expect(readMaterial(reply(null))).toBeNull();
    expect(readModel(reply(null))).toBeNull();
  });
});

const item = (over: Partial<Item>) => ({ kind: "entity", id: "1", label: "light", name: "", parent: null, model: "", ...over }) as Item;

describe("outline", () => {
  const items = [
    item({ kind: "brush", label: "brick/wall01", id: "5" }),
    item({ label: "func_door", name: "front" }),
    item({ kind: "brush", label: "wood/door", parent: 1 }),
    item({ label: "prop_static", model: "models/a/barrel.mdl" }),
  ];
  it("groups by class with the world first, and folds groups", () => {
    const rows = outline(items, new Set(["func_door"]), "");
    expect(rows.map((r) => r.label)).toEqual(["World brushes", "func_door", "front", "prop_static"]);
  });
  it("finds by name, model or number and opens what it finds", () => {
    expect(outline(items, new Set(), "BARREL").map((r) => r.label)).toEqual(["prop_static", "barrel"]);
    expect(outline(items, new Set(), "#5")).toHaveLength(2);
    expect(outline(items, new Set(), "nothing")).toEqual([]);
  });
});

it("knows which surfaces are for the compiler", () => {
  expect(isTool("tools/toolsclip")).toBe(true);
  expect(isTool("tools/toolsblack")).toBe(false);
  expect(isTool("brick/tools")).toBe(false);
});
