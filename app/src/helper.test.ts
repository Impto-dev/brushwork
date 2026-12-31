import { expect, it } from "vitest";
import { beforeAll, isUndone, keepUpTo, ownLost, type HelperStep, type Versions } from "./helper";

const step = (id: number, before: number | null, after: number | null): HelperStep => ({ id, text: "", icon: "", detail: "", failed: false, before, after });
// You made 2, the helper 3 and 4, then you 5.
const versions: Versions = [[1, false], [2, false], [3, true], [4, true], [5, false]];
const steps = [step(1, null, null), step(2, 2, 3), step(3, 3, 4)];

it("undoes everything the helper did, and says what of yours goes along", () => {
  expect(beforeAll(steps, versions)).toBe(2);
  expect(ownLost(versions, 2)).toBe(1);
  expect(ownLost(versions.slice(0, 4), 2)).toBe(0);
});

it("can keep a step and take back what came later", () => {
  expect(steps.map((s) => keepUpTo(s, versions))).toEqual([null, 3, 4]);
  // Nothing came after the last one.
  expect(keepUpTo(steps[2]!, versions.slice(0, 4))).toBeNull();
});

it("knows which steps are gone", () => {
  const back = versions.slice(0, 3);
  expect(steps.map((s) => isUndone(s, back))).toEqual([false, false, true]);
  expect(beforeAll(steps, versions.slice(0, 2))).toBeNull();
  // Another map was opened.
  expect(beforeAll(steps, [[9, false]])).toBeNull();
});
