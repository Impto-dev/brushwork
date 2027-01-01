import { expect, test } from "vitest";
import { kinds, placeAll, shareWords, sizeOf, whyNone, worthIt, type Point, type Reflections } from "./reflect";

const point = (some: Partial<Point> = {}): Point => ({ key: 1, name: "", at: [0, 0, 72], size: "0", made: false, ...some });
const state = (some: Partial<Reflections> = {}): Reflections => ({ points: [], missing: [], open: false, shiny: true, changed: false, hdr: false, plain: false, built: true, ...some });

test("offers reflections only when they change something", () => {
  expect(worthIt(state({ missing: [[0, 0, 72]] }))).toBe(true);
  expect(worthIt(state({ points: [point()] }))).toBe(true);
  expect(worthIt(state({ points: [point({ made: true })], missing: [[0, 0, 72]], changed: true }))).toBe(false);
  expect(worthIt(state({ points: [point()], shiny: false }))).toBe(false);
  expect(worthIt(state({ points: [point()], open: true }))).toBe(false);
  expect(worthIt(state())).toBe(false);
});

test("says why there can be none", () => {
  expect(whyNone(state({ points: [point()] }))).toBe(null);
  expect(whyNone(state({ open: true }))).toContain("hole");
  expect(whyNone(state())).toContain("closed room");
});

test("knows the size of the pictures", () => {
  expect(sizeOf([])).toBe("6");
  expect(sizeOf([point(), point({ size: "" }), point({ size: "6" })])).toBe("6");
  expect(sizeOf([point(), point({ size: "8" })])).toBe("");
  expect(placeAll([[1, 2, 3]], "")).toEqual({ do: "addEntities", list: [{ class: "env_cubemap", origin: [1, 2, 3], values: [["cubemapsize", "6"]] }] });
});

test("says what goes to the Workshop", () => {
  expect(shareWords(null)).toBe("");
  expect(shareWords(state({ shiny: false }))).toBe("");
  expect(shareWords(state({ points: [point()] }))).toBe("without reflections");
  expect(shareWords(state({ points: [point({ made: true })] }))).toBe("with reflections");
  expect(shareWords(state({ points: [point({ made: true })], changed: true }))).toBe("with older reflections");
  expect(kinds("both")).toEqual({ hdr: true, plain: true });
  expect(kinds("plain")).toEqual({ hdr: false, plain: true });
});
