import { expect, test } from "vitest";
import { allLinked, board, linkedWith, strandPath, WIDE } from "./board";
import { classes, mapOf, thing } from "./linkmap";
import { Wiring } from "./links";

const NONE = new Set<string>();
const w = new Wiring(
  mapOf(
    thing(1, "func_button", "go", [["OnPressed", "gate,Open,,0,-1"], ["OnPressed", "nobody,Open,,0,-1"], ["OnPressed", "!activator,Ignite,,0,-1"]]),
    thing(2, "func_door", "gate", [["OnFullyOpen", "gate,close,,5,-1"], ["OnFullyClosed", "lamp,TurnOff,,0,-1"]]),
    thing(3, "light", "lamp"),
    thing(4, "logic_timer", "", [["OnTimer", "a,Trigger,,0,-1"]]),
    thing(5, "logic_relay", "a"),
    thing(6, "light", "alone"),
  ),
  classes,
);

test("what is selected brings along all it is linked with", () => {
  expect([...linkedWith(w, [3])].sort()).toEqual([1, 2, 3]);
  expect([...linkedWith(w, [6])]).toEqual([6]);
  expect([...allLinked(w)].sort()).toEqual([1, 2, 3, 4, 5]);
});

test("boxes go from left to right, with a box for what is missing", () => {
  const { boxes, strands } = board(w, [1, 2, 3], new Set(["1 1"]), {}, NONE);
  const box = (id: string) => boxes.find((b) => b.id === id)!;
  expect(box("#1").x).toBeLessThan(box("#2").x);
  expect(box("#2").x).toBeLessThan(box("#3").x);
  expect(box("?nobody")).toMatchObject({ item: null, group: "lost", about: "nobody: not in the map" });
  expect(box("?!activator").title).toBe("Player");
  expect(box("#2").ins.map((p) => p.words)).toEqual(["open", "close"]);
  expect(strands.find((s) => s.id === "1 1")!.bad).toBe(true);
  expect(strands).toHaveLength(5);
  // Boxes in one column never touch.
  const column = boxes.filter((b) => b.x === box("#2").x).sort((a, b) => a.y - b.y);
  for (let i = 1; i < column.length; i++) expect(column[i].y).toBeGreaterThan(column[i - 1].y + column[i - 1].high);
});

test("a box stays where you put it, and always has a dot to drag from", () => {
  const { boxes } = board(w, [1, 6], NONE, { "#1": [500, 40] }, NONE);
  expect(boxes[0]).toMatchObject({ x: 500, y: 40 });
  // The button starts things. You can still drop a line on it.
  expect(boxes[0].ins).toHaveLength(0);
  expect(boxes[1].ins).toHaveLength(1);
  expect(boxes[1].outs).toHaveLength(0);
  const open = board(w, [2], NONE, {}, new Set(["#2"])).boxes[0];
  expect(open.outs.map((p) => p.name)).toEqual(["OnFullyOpen", "OnFullyClosed", "OnOpen", "OnClose"]);
});

test("lines run from the right side of one box to the left side of the other", () => {
  const { strands } = board(w, [1, 2, 3], NONE, {}, NONE);
  for (const s of strands) {
    const { d } = strandPath(s);
    expect(d.startsWith(`M${s.from.x + WIDE} ${s.from.y + s.y1}`)).toBe(true);
    expect(d.endsWith(`${s.to.x} ${s.to.y + s.y2}`)).toBe(true);
  }
});

test("a thing goes right of everything that sets it off, also when things go round", () => {
  const round = new Wiring(
    mapOf(
      thing(1, "func_button", "b", [["OnPressed", "x,Trigger,,0,-1"], ["OnPressed", "z,TurnOn,,0,-1"]]),
      thing(2, "logic_relay", "x", [["OnTrigger", "y,Trigger,,1,-1"]]),
      thing(3, "logic_relay", "y", [["OnTrigger", "x,Trigger,,1,-1"], ["OnTrigger", "z,TurnOff,,0,-1"]]),
      thing(4, "light", "z"),
    ),
    classes,
  );
  const xs = board(round, [1, 2, 3, 4], NONE, {}, NONE).boxes.map((b) => b.x);
  expect(xs).toEqual([26, 326, 626, 926]);
  // A long chain, and a ring without a first one.
  const many = Array.from({ length: 3000 }, (_, i) => thing(i + 1, "logic_relay", `r${i}`, [["OnTrigger", `r${(i + 1) % 3000},Trigger,,1,-1`]]));
  expect(new Set(board(new Wiring(mapOf(...many), classes), many.map((m) => m.key), NONE, {}, NONE).boxes.map((b) => b.x)).size).toBe(3000);
});
