import { expect, test } from "vitest";
import { canLink, firstMode, PREFS, readPrefs } from "./prefs";

test("damaged or half saved preferences fall back to how they come", () => {
  for (const bad of [null, "", "{", "null", "5", '"x"', '{"beginner":3,"start":"moon"}', '{"beginner":null}']) expect(readPrefs(bad)).toEqual(PREFS);
  const half = readPrefs('{"beginner":{"board":true,"lines":"yes"},"start":"advanced","news":false,"walk":"game"}');
  expect(half.news).toBe(false);
  expect(half.walk).toBe("game");
  expect(half.beginner).toEqual({ ...PREFS.beginner, board: true });
  expect(half.advanced).toEqual(PREFS.advanced);
  expect(firstMode(half, "beginner")).toBe("advanced");
  expect(readPrefs(JSON.stringify(half))).toEqual(half);
});

test("the last mode opens unless you chose one", () => {
  expect(firstMode(PREFS, "advanced")).toBe("advanced");
  expect(firstMode(PREFS, null)).toBe("beginner");
  expect(canLink({ say: false, board: false, lines: false, test: true })).toBe(false);
});
