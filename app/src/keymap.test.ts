import { describe, expect, it } from "vitest";
import { ACTIONS, active, assign, find, PRESETS, readKeys, show, type Keys } from "./keymap";

const press = (code: string, held = "") => ({ code, ctrlKey: held.includes("c"), shiftKey: held.includes("s"), altKey: held.includes("a") });

describe.each(Object.entries(PRESETS))("%s keys", (_name, keys) => {
  it("give every action a key", () => expect(ACTIONS.filter(([id]) => !keys[id]?.length)).toEqual([]));
  it("never use one key twice", () => {
    const all = Object.values(keys).flat();
    expect(all.filter((k, i) => all.indexOf(k) !== i)).toEqual([]);
  });
});

it("finds what a key does", () => {
  expect(find(PRESETS.blender, press("KeyG"))).toBe("move");
  expect(find(PRESETS.blender, press("KeyD", "s"))).toBe("copy");
  expect(find(PRESETS.blender, press("KeyG", "c"))).toBeNull();
  expect(find(PRESETS.blender, press("KeyG", "a"))).toBeNull();
  expect(find(PRESETS.blender, press("ShiftLeft", "s"))).toBeNull();
  expect(find(PRESETS.hammer, press("KeyX", "s"))).toBe("cut");
  expect(["", "s", "a", "c"].map((held) => find(PRESETS.hammer, press("End", held)))).toEqual(["rest", "restUp", "restWall", "fall"]);
});

it("moves a key from one action to another", () => {
  const next = assign(PRESETS.blender, "block", "KeyG") as { keys: Keys; took: string | null };
  expect([next.keys.block, next.keys.move, next.took]).toEqual([["KeyG"], [], "Move"]);
  expect(PRESETS.blender.move).toEqual(["KeyG"]);
  // Delete still works, so nobody needs to be told.
  expect(assign(PRESETS.blender, "block", "KeyX")).toMatchObject({ took: null, keys: { delete: ["Delete"] } });
  expect(assign(PRESETS.blender, "block", "Ctrl+KeyS")).toHaveProperty("error");
});

it("remembers your own keys and survives damage", () => {
  const own = { ...PRESETS.blender, move: ["KeyM"] };
  expect(active(readKeys(JSON.stringify({ preset: "own", own }))).move).toEqual(["KeyM"]);
  for (const bad of [null, "", "null", "{", '{"preset":"other","own":{"move":3}}']) expect(active(readKeys(bad))).toEqual(PRESETS.blender);
});

it("writes keys the way they are printed", () => expect(["Ctrl+Shift+KeyZ", "BracketLeft", "Digit1", "F9"].map(show)).toEqual(["Ctrl+Shift+Z", "[", "1", "F9"]));
