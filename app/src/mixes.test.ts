import { expect, it } from "vitest";
import { nextProp, percents, readBrush, readMixes } from "./mixes";
import { BRUSH } from "./viewport/props";

const one = { model: "models/a.mdl", class: "prop_static", share: 30, box: { low: [0, 0, 0], high: [1, 1, 1] } };

it("remembers the brush and survives damage", () => {
  const brush = { ...BRUSH, size: 200, mix: [one] };
  expect(readBrush(JSON.stringify(brush))).toEqual(brush);
  for (const bad of [null, "{", "3", '{"mix":[{"model":3},null],"size":"big"}']) expect(readBrush(bad)).toEqual(BRUSH);
  expect(readBrush('{"size":99999}').size).toBe(1024);
  expect(readMixes(JSON.stringify({ Rubble: [one], Empty: [] }))).toEqual({ Rubble: [one] });
  expect([readMixes("[]"), readMixes("x")]).toEqual([{}, {}]);
});

it("shows shares as parts of the whole", () => expect(percents([one, { ...one, share: 90 }] as never)).toEqual([25, 75]));

it("goes through the props of a folder", () => {
  const all = ["a/one", "a/one_gib01", "a/two", "a/b/deep", "c/x"];
  expect(nextProp(all, "models/a/one.mdl", 1)).toBe("models/a/two.mdl");
  expect(nextProp(all, "models/a/one.mdl", -1)).toBe("models/a/two.mdl");
  expect(nextProp(all, "models/c/x.mdl", 1)).toBeNull();
});
