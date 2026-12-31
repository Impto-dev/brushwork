import { expect, test } from "vitest";
import { amount, fixAll, fixGroup, fullestFirst, level, percent, roomNow, usersOf, warning, warningIn, type Count, type Group, type Room, type What } from "./room";

const count = (what: What, used: number, most = 65536): Count => ({ what, used, most });
const group = (some: Partial<Group>): Group => ({ by: "thing", name: "brick/wall", count: 1, corners: 0, faces: 0, live: 0, keys: [1], prop: true, ...some });
const room = (counts: Count[], some: Partial<Room> = {}): Room => ({ counts, groups: [], small: [], idle: [], ...some });

test("changes since the last build are added to what the game counted", () => {
  const built = { guess: room([count("corners", 1000), count("live", 5)]), counted: [count("corners", 2500), count("joins", 700)], time: 0 };
  const now = roomNow(room([count("corners", 1100), count("live", 9)]), built);
  expect(Object.fromEntries(now.map((c) => [c.what, c.used]))).toEqual({ corners: 2600, joins: 700, live: 9 });
  // It can't go below nothing.
  expect(roomNow(room([count("corners", 0)]), { ...built, counted: [count("corners", 10)] })[0].used).toBe(0);
  expect(roomNow(room([count("faces", 3)]), null)).toEqual([count("faces", 3)]);
});

test("warns only when something is nearly full", () => {
  expect(warningIn(fullestFirst([count("corners", 100), count("switched", 70, 96)]))).toBe(null);
  expect(warningIn(fullestFirst([count("corners", 100), count("switched", 80, 96)]))?.what).toBe("switched");
  expect(warningIn([])).toBe(null);
});

test("says it as a percent or a number", () => {
  const c = count("corners", 56400);
  expect(warning(c, "percent")).toBe("Corners 86% full");
  expect(warning(c, "number")).toBe("Corners 56,400 of 65,536");
  expect(level(count("live", 0, 8192), "percent")).toBe("0%");
  expect([percent(1, 65536), percent(65535, 65536), percent(65536, 65536), percent(80000, 65536)]).toEqual(["<1%", "99%", "100%", "122%"]);
  expect([amount(1300, 65536, "percent"), amount(9000, 65536, "percent"), amount(9000, 65536, "number")]).toEqual(["2.0%", "14%", "9,000"]);
});

test("lists what uses the most of one limit", () => {
  const r = room([], { groups: [group({ corners: 5, faces: 90 }), group({ corners: 50, faces: 9, keys: [2] }), group({ by: "class", name: "light", live: 0 }), group({ by: "class", name: "prop_dynamic", live: 3, count: 4 })] });
  expect(usersOf(r, "corners", "thing").map((u) => u.size)).toEqual([50, 5]);
  expect(usersOf(r, "faces", "thing").map((u) => u.size)).toEqual([90, 9]);
  expect(usersOf(r, "live", "class").map((u) => u.group.name)).toEqual(["prop_dynamic"]);
  expect(usersOf(r, "land", "thing")).toEqual([]);
});

test("offers only fixes that help", () => {
  const r = room([], { small: [[1, 2], [3]], idle: [7] });
  expect(fixAll(r, "portals")).toEqual({ fix: { do: "detail", groups: [[1, 2], [3]] }, label: "Turn 3 small brushes into detail" });
  expect(fixAll(r, "live")?.label).toBe("Make 1 prop static");
  expect(fixAll(r, "corners")).toBe(null);
  expect(fixAll(room([]), "portals")).toBe(null);
  expect(fixGroup(group({ keys: [4] }), "corners")).toEqual({ do: "props", keys: [4], name: "wall" });
  expect(fixGroup(group({ prop: false }), "corners")).toBe(null);
  expect(fixGroup(group({}), "live")).toBe(null);
});
