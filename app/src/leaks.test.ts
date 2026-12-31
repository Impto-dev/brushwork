import { expect, test } from "vitest";
import { commandFor, countText, justOpened, pointOn, sizeOf, wordsFor, type Hole, type Leaks } from "./leaks";
import { isShort, PREFS, readPrefs } from "./prefs";

const hole = (some: Partial<Hole>): Hole => ({ kind: "gap", keys: [1], class: "", way: [], fill: null, ...some });
const fill = { low: [512, 100, 0] as [number, number, number], high: [528, 134, 256] as [number, number, number], material: "brick/wall" };
const leaks = (holes: Hole[], some: Partial<Leaks> = {}): Leaks => ({ ready: true, holes, more: false, ...some });

test("says how big a gap is and closes it", () => {
  expect(sizeOf(fill)).toEqual([34, 256]);
  const h = hole({ fill });
  expect(wordsFor(h).short).toBe("Gap of 34 × 256");
  expect(commandFor(h)).toEqual({ do: "addBlock", low: fill.low, high: fill.high, material: "brick/wall" });
  expect(wordsFor(hole({})).fix).toBe(null);
});

test("only offers a fix that there is a change for", () => {
  const all = [hole({}), hole({ fill }), ...["", "func_detail", "func_door"].map((c) => hole({ kind: "soft", class: c })), hole({ kind: "outside", class: "prop_physics" }), hole({ kind: "stuck", class: "light" })];
  for (const h of all) expect(!!commandFor(h), h.kind + h.class).toBe(!!wordsFor(h).fix);
  expect(commandFor(all[3])).toEqual({ do: "untie", keys: [1] });
  expect(wordsFor(all[5]).title).toBe("The prop is outside");
});

test("counts the holes", () => {
  expect([leaks([]), leaks([hole({})]), leaks([hole({}), hole({})], { more: true })].map(countText)).toEqual(["No holes", "1 hole in the map", "2+ holes in the map"]);
});

test("follows the way out", () => {
  const way: [number, number, number][] = [[0, 0, 0], [10, 0, 0], [10, 30, 0]];
  expect([0, 0.25, 0.5, 1, 7].map((n) => pointOn(way, n))).toEqual([[0, 0, 0], [10, 0, 0], [10, 10, 0], [10, 30, 0], [10, 30, 0]]);
  expect(pointOn([[1, 2, 3]], 0.5)).toEqual([1, 2, 3]);
});

test("tells only when a closed map opens", () => {
  const open = leaks([hole({})]);
  expect(justOpened(leaks([]), open)).toBe(true);
  expect(justOpened(open, open)).toBe(false);
  expect(justOpened(null, open)).toBe(false);
  // Nothing was in it yet, so it was not closed either.
  expect(justOpened(leaks([], { ready: false }), open)).toBe(false);
});

test("keeps what people prefer", () => {
  expect(readPrefs(null)).toEqual(PREFS);
  expect(readPrefs("nonsense")).toEqual(PREFS);
  expect(readPrefs("null")).toEqual(PREFS);
  expect(readPrefs('{"tell":false,"panels":"full","look":3}')).toEqual({ ...PREFS, tell: false, panels: "full" });
  expect([isShort(PREFS, true), isShort(PREFS, false), isShort({ ...PREFS, panels: "short" }, false), isShort({ ...PREFS, panels: "full" }, true)]).toEqual([true, false, true, false]);
});
